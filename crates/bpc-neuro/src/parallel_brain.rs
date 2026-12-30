use crate::aligned_potentials::{POTENTIALS_PER_LINE, PotentialLine};
use crate::aligned_weights::SynapseShard;
use crate::parallel_axis::{axis_wave, parallel_tropical_resonance};
use crate::snn_core::{
    ActiveMask, AsyncWave, INHIBITION_STRENGTH, LEAK_DIVISOR, LayerTrace, SnnCore, SnnLayer,
    SnnOutput, SpikeTrace,
};
use crate::spike7d::{AXES, SpikeState7D};
use std::thread;

pub use crate::parallel_axis::{AxisWave, parallel_axis_wave};
pub use crate::synapse_batch::{
    BatchAggregate, SynapseBatch, build_synapse_batch, parallel_cpu_aggregate,
};

fn worker_count(tasks: usize) -> usize {
    let available = thread::available_parallelism().map_or(1, |value| value.get());
    available.min(tasks.max(1)).max(1)
}

fn chunk_size(tasks: usize, workers: usize) -> usize {
    tasks.div_ceil(workers.max(1)).max(1)
}

fn integrate_chunk(
    shards: &mut [SynapseShard],
    lines: &mut [PotentialLine],
    active: &ActiveMask,
    threshold: i16,
    inhib_start: usize,
) -> u32 {
    let mut inhib_spikes = 0_u32;
    for (shard, line) in shards.iter_mut().zip(lines.iter_mut()) {
        let values = line.values_mut();
        let len = shard.len.min(values.len());
        for slot in values.iter_mut().take(len) {
            let leak = *slot / LEAK_DIVISOR;
            *slot = slot.saturating_sub(leak);
        }
        if !active.is_empty() {
            for pre in active {
                let Some(source) = shard.lines.get(pre).map(|line| line.values()) else {
                    continue;
                };
                for (target, &weight) in values.iter_mut().take(len).zip(source.iter()) {
                    *target = target.saturating_add(i16::from(weight));
                }
            }
        }
        let end = shard.start.saturating_add(len);
        if end > inhib_start {
            for local in 0..len {
                let post = shard.start.saturating_add(local);
                if post >= inhib_start && values.get(local).is_some_and(|value| *value >= threshold)
                {
                    inhib_spikes = inhib_spikes.saturating_add(1);
                }
            }
        }
    }
    inhib_spikes
}

fn phase_one(layer: &mut SnnLayer, active: &ActiveMask) -> u32 {
    let threshold = layer.threshold;
    let inhib_start = layer.inhibitory_start();
    let (weights, potentials) = (&mut layer.weights, &mut layer.potentials);
    let shards = weights.shards_mut();
    let lines = potentials.lines_mut();
    let count = shards.len().min(lines.len());
    if count == 0 {
        return 0;
    }
    let workers = worker_count(count);
    let chunk = chunk_size(count, workers);
    thread::scope(|scope| {
        let mut handles = Vec::new();
        for (shard_chunk, line_chunk) in shards.chunks_mut(chunk).zip(lines.chunks_mut(chunk)) {
            handles.push(scope.spawn(move || {
                integrate_chunk(shard_chunk, line_chunk, active, threshold, inhib_start)
            }));
        }
        let mut total = 0_u32;
        for handle in handles {
            if let Ok(part) = handle.join() {
                total = total.saturating_add(part);
            }
        }
        total
    })
}

#[derive(Default)]
struct PhaseTwoChunk {
    active: Vec<usize>,
    scores: Vec<i16>,
}

fn finalize_chunk(
    lines: &mut [PotentialLine],
    base: usize,
    outputs: usize,
    threshold: i16,
    penalty: i16,
    inhib_start: usize,
) -> PhaseTwoChunk {
    let mut out = PhaseTwoChunk::default();
    for (line_index, line) in lines.iter_mut().enumerate() {
        let start = base.saturating_add(line_index.saturating_mul(POTENTIALS_PER_LINE));
        let len = outputs.saturating_sub(start).min(POTENTIALS_PER_LINE);
        for (local, slot) in line.values_mut().iter_mut().take(len).enumerate() {
            let post = start.saturating_add(local);
            if post < inhib_start {
                *slot = slot.saturating_sub(penalty);
            }
            let score = *slot;
            out.scores.push(score);
            if score >= threshold {
                *slot = slot.saturating_sub(threshold);
                if post < inhib_start {
                    out.active.push(post);
                }
            }
        }
    }
    out
}

fn phase_two(layer: &mut SnnLayer, penalty: i16) -> (Vec<usize>, Vec<i16>) {
    let outputs = layer.outputs;
    let threshold = layer.threshold;
    let inhib_start = layer.inhibitory_start();
    let lines = layer.potentials.lines_mut();
    let count = lines.len();
    if count == 0 {
        return (Vec::new(), Vec::new());
    }
    let workers = worker_count(count);
    let chunk = chunk_size(count, workers);
    thread::scope(|scope| {
        let mut handles = Vec::new();
        let mut line_index = 0_usize;
        for line_chunk in lines.chunks_mut(chunk) {
            let base = line_index.saturating_mul(POTENTIALS_PER_LINE);
            line_index = line_index.saturating_add(line_chunk.len());
            handles.push(scope.spawn(move || {
                finalize_chunk(line_chunk, base, outputs, threshold, penalty, inhib_start)
            }));
        }
        let mut active = Vec::new();
        let mut scores = Vec::with_capacity(outputs);
        for handle in handles {
            if let Ok(part) = handle.join() {
                active.extend(part.active);
                scores.extend(part.scores);
            }
        }
        (active, scores)
    })
}

pub fn parallel_layer_step(layer: &mut SnnLayer, active: &ActiveMask) -> (ActiveMask, Vec<i16>) {
    let inhib_spikes = phase_one(layer, active);
    let penalty = if inhib_spikes == 0 {
        0
    } else {
        i16::try_from(inhib_spikes)
            .unwrap_or(i16::MAX)
            .saturating_mul(INHIBITION_STRENGTH)
    };
    let (indices, scores) = phase_two(layer, penalty);
    let mut post = ActiveMask::new(layer.outputs);
    for index in indices {
        post.insert(index);
    }
    (post, scores)
}

pub fn parallel_forward(core: &mut SnnCore, input: &SpikeState7D) -> SnnOutput {
    let mut trace_layers = Vec::with_capacity(core.layers.len());
    let mut logits = Vec::new();
    let axis_results = thread::scope(|scope| {
        let mut handles = Vec::with_capacity(AXES);
        for axis in 0..AXES {
            handles.push(scope.spawn(move || axis_wave(axis, input, input)));
        }
        let first_inputs = core.layers.first().map_or(0, |layer| layer.inputs);
        let mut wave = AsyncWave::new(core.layers.len().saturating_add(1));
        wave.seed_from_state(input, first_inputs);
        for index in 0..core.layers.len() {
            let pre_mask = wave.active(index).cloned().unwrap_or_default();
            let pre_indices = pre_mask.to_indices();
            let layer = &mut core.layers[index];
            let (post_mask, scores) = parallel_layer_step(layer, &pre_mask);
            let post_indices = post_mask.to_indices();
            trace_layers.push(LayerTrace {
                pre: pre_indices,
                post: post_indices,
            });
            wave.set_layer(index.saturating_add(1), post_mask);
            logits = scores;
        }
        let mut results = Vec::with_capacity(AXES);
        for handle in handles {
            if let Ok(item) = handle.join() {
                results.push(item);
            }
        }
        results
    });
    let tropical = parallel_tropical_resonance(&logits);
    let mut axis_resonance = [0_u32; AXES];
    for item in &axis_results {
        if let Some(slot) = axis_resonance.get_mut(item.axis) {
            *slot = item.resonance;
        }
    }
    core.tick = core.tick.wrapping_add(1);
    SnnOutput {
        logits,
        trace: SpikeTrace {
            layers: trace_layers,
        },
        tropical: tropical.value(),
        axis_resonance,
    }
}

#[cfg(test)]
#[path = "parallel_brain_tests.rs"]
mod tests;
