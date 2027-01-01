use crate::gpu_snn_types::{
    AXES, BRAID_WORDS, GpuSnnConfig, GpuSnnOutput, INITIAL_THRESHOLD, POTENTIAL_OFFSET,
    REFRACTORY_OFFSET, REFRACTORY_TICKS, SPIKE_OFFSET, STATE_STRIDE, SnnBackend, THRESHOLD_MAX,
    THRESHOLD_MIN, WORDS_PER_AXIS, active_ratio_ppm,
};
use crate::{NeuroError, Result, usize_to_u32};

struct StepInputs<'a> {
    weights: &'a [i32],
    drive: &'a [i32],
    thresholds: &'a [i32],
}

fn step_neuron(
    state: &[u32],
    out: &mut [u32],
    inputs: &StepInputs<'_>,
    config: &GpuSnnConfig,
    tick: u32,
    idx: usize,
) -> bool {
    let weights = inputs.weights;
    let drive = inputs.drive;
    let thresholds = inputs.thresholds;
    let n = config.neurons;
    let batch_idx = idx / n;
    let post = idx % n;
    let base = idx.saturating_mul(STATE_STRIDE);
    let mut resonance_sum = 0_i32;
    for pre in 0..n {
        let pre_base = (batch_idx * n + pre) * STATE_STRIDE;
        let mut coinc = 0_u32;
        for w in 0..BRAID_WORDS {
            let left = state.get(pre_base + w).copied().unwrap_or(0);
            let right = state.get(base + w).copied().unwrap_or(0);
            coinc = coinc.wrapping_add((left & right).count_ones());
        }
        let weight = weights.get(pre * n + post).copied().unwrap_or(0);
        resonance_sum =
            resonance_sum.wrapping_add(i32::try_from(coinc >> 3).unwrap_or(0).wrapping_mul(weight));
    }
    let old_pot = i32::from_ne_bytes(
        state
            .get(base + POTENTIAL_OFFSET)
            .copied()
            .unwrap_or(0)
            .to_ne_bytes(),
    );
    let old_ref = state.get(base + REFRACTORY_OFFSET).copied().unwrap_or(0);
    let leak = old_pot - old_pot / 4;
    let inject = drive.get(idx).copied().unwrap_or(0);
    let membrane = leak
        .wrapping_add(resonance_sum)
        .wrapping_add(inject)
        .clamp(-32768, 32767);
    let mut fired = 0_u32;
    let mut new_ref = old_ref;
    let mut stored_pot = membrane;
    if old_ref > 0 {
        new_ref = old_ref - 1;
    } else if membrane >= thresholds.get(post).copied().unwrap_or(INITIAL_THRESHOLD) {
        fired = 1;
        new_ref = REFRACTORY_TICKS;
        stored_pot = 0;
    }
    if fired != 0 {
        for axis in 0..AXES {
            let axis_u32 = usize_to_u32(axis);
            let post_u32 = usize_to_u32(post);
            let batch_u32 = usize_to_u32(batch_idx);
            let bit = (tick
                .wrapping_mul(29)
                .wrapping_add(axis_u32.wrapping_mul(37))
                .wrapping_add(post_u32.wrapping_mul(13))
                .wrapping_add(batch_u32.wrapping_mul(11)))
                & 255;
            let word = axis * WORDS_PER_AXIS + usize::try_from(bit >> 5).unwrap_or(0);
            let slot = out.get_mut(base + word);
            if let Some(value) = slot {
                let original = state.get(base + word).copied().unwrap_or(0);
                *value = original | (1_u32 << (bit & 31));
            }
        }
    }
    if let Some(slot) = out.get_mut(base + POTENTIAL_OFFSET) {
        *slot = u32::from_ne_bytes(stored_pot.to_ne_bytes());
    }
    if let Some(slot) = out.get_mut(base + REFRACTORY_OFFSET) {
        *slot = new_ref;
    }
    if let Some(slot) = out.get_mut(base + SPIKE_OFFSET) {
        *slot = fired;
    }
    fired != 0
}

fn update_thresholds(
    out_state: &[u32],
    thresholds: &mut [i32],
    config: &GpuSnnConfig,
    total_spikes: u32,
) {
    let n = config.neurons;
    let total_neurons = config.batch.saturating_mul(n);
    let low = (usize_to_u32(total_neurons) * config.target_low_percent) / 100;
    let high = (usize_to_u32(total_neurons) * config.target_high_percent) / 100;
    if total_spikes >= low && total_spikes <= high {
        return;
    }
    let up = total_spikes > high;
    for neuron in 0..n {
        let mut fired_count = 0_u32;
        for batch_idx in 0..config.batch {
            let idx = batch_idx * n + neuron;
            let value = out_state
                .get(idx * STATE_STRIDE + SPIKE_OFFSET)
                .copied()
                .unwrap_or(0)
                .min(1);
            fired_count = fired_count.saturating_add(value);
        }
        let threshold = thresholds.get_mut(neuron);
        let Some(slot) = threshold else {
            continue;
        };
        if up {
            let bump = 1_i32.saturating_add(
                i32::try_from(fired_count)
                    .unwrap_or(i32::MAX)
                    .saturating_mul(2),
            );
            *slot = slot
                .saturating_add(bump)
                .clamp(THRESHOLD_MIN, THRESHOLD_MAX);
        } else {
            let drop = if fired_count == 0 { 2 } else { 1 };
            *slot = slot
                .saturating_sub(drop)
                .clamp(THRESHOLD_MIN, THRESHOLD_MAX);
        }
    }
}

fn extract_spikes(state: &[u32], config: &GpuSnnConfig) -> Vec<u32> {
    let count = config.batch.saturating_mul(config.neurons);
    let mut spikes = Vec::with_capacity(count);
    for idx in 0..count {
        let value = state
            .get(idx * STATE_STRIDE + SPIKE_OFFSET)
            .copied()
            .unwrap_or(0);
        spikes.push(value);
    }
    spikes
}

fn extract_potentials(state: &[u32], config: &GpuSnnConfig) -> Vec<i32> {
    let count = config.batch.saturating_mul(config.neurons);
    let mut potentials = Vec::with_capacity(count);
    for idx in 0..count {
        let raw = state
            .get(idx * STATE_STRIDE + POTENTIAL_OFFSET)
            .copied()
            .unwrap_or(0);
        potentials.push(i32::from_ne_bytes(raw.to_ne_bytes()));
    }
    potentials
}

pub fn run_cpu_reference(
    config: &GpuSnnConfig,
    weights: &[i8],
    drive: &[i32],
) -> Result<GpuSnnOutput> {
    config.validate()?;
    let expected_weights = config
        .neurons
        .checked_mul(config.neurons)
        .ok_or_else(|| NeuroError::Model("gpu snn weight size overflow".to_owned()))?;
    if weights.len() != expected_weights {
        return Err(NeuroError::Model(
            "gpu snn weights length does not match neurons".to_owned(),
        ));
    }
    let total = config.spike_len()?;
    if drive.len() != total {
        return Err(NeuroError::Model(
            "gpu snn drive length does not match batch".to_owned(),
        ));
    }
    let state_len = config
        .state_len()?
        .checked_div(4)
        .ok_or_else(|| NeuroError::Model("gpu snn state size overflow".to_owned()))?;
    let weights_i32: Vec<i32> = weights.iter().map(|value| i32::from(*value)).collect();
    let mut thresholds = vec![INITIAL_THRESHOLD; config.neurons];
    let mut state = vec![0_u32; state_len];
    let mut tick_spikes = Vec::with_capacity(config.ticks);
    let mut active_ratios_ppm = Vec::with_capacity(config.ticks);
    for tick in 0..config.ticks {
        let mut out = state.clone();
        let mut fired = 0_u32;
        let tick_u32 = usize_to_u32(tick);
        let inputs = StepInputs {
            weights: &weights_i32,
            drive,
            thresholds: &thresholds,
        };
        for idx in 0..total {
            if step_neuron(&state, &mut out, &inputs, config, tick_u32, idx) {
                fired = fired.saturating_add(1);
            }
        }
        update_thresholds(&out, &mut thresholds, config, fired);
        tick_spikes.push(fired);
        active_ratios_ppm.push(active_ratio_ppm(fired, total));
        state = out;
    }
    Ok(GpuSnnOutput {
        backend: SnnBackend::CpuReference,
        spikes: extract_spikes(&state, config),
        potentials: extract_potentials(&state, config),
        thresholds,
        state,
        tick_spikes,
        active_ratios_ppm,
    })
}
