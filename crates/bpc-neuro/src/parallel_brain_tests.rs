use super::{
    AxisWave, build_synapse_batch, parallel_axis_wave, parallel_cpu_aggregate, parallel_layer_step,
    parallel_tropical_resonance,
};
use crate::aligned_potentials::PotentialLine;
use crate::aligned_weights::{SynapseShard, WeightLine};
use crate::galois256::gf_mul;
use crate::parallel_axis::axis_wave;
use crate::parallel_stdp::{parallel_apply_trace, parallel_reinforce_target};
use crate::snn_core::{
    ActiveMask, INHIBITION_STRENGTH, LEAK_DIVISOR, LayerTrace, SnnCore, SnnLayer, SpikeTrace,
};
use crate::spike7d::{AXES, SpikeState7D, token_state};
use crate::tropical::Tropical;

fn sequential_step(layer: &SnnLayer, pre_active: &[usize]) -> (Vec<usize>, Vec<i16>, Vec<i16>) {
    let mut potentials: Vec<i16> = layer.potentials.iter().collect();
    for (post, slot) in potentials.iter_mut().enumerate().take(layer.outputs) {
        let value = *slot;
        let leak = value / LEAK_DIVISOR;
        let mut updated = value.saturating_sub(leak);
        for &pre in pre_active {
            if let Some(weight) = layer.weights.get_pair(pre, post) {
                updated = updated.saturating_add(i16::from(weight));
            }
        }
        *slot = updated;
    }
    let inhib_start = layer.inhibitory_start();
    let mut inhib_spikes = 0_i16;
    for slot in potentials
        .iter()
        .skip(inhib_start)
        .take(layer.outputs.saturating_sub(inhib_start))
    {
        if *slot >= layer.threshold {
            inhib_spikes = inhib_spikes.saturating_add(1);
        }
    }
    let penalty = inhib_spikes.saturating_mul(INHIBITION_STRENGTH);
    let mut active = Vec::new();
    let mut scores = Vec::with_capacity(layer.outputs);
    for (post, slot) in potentials.iter_mut().enumerate().take(layer.outputs) {
        if post < inhib_start {
            *slot = slot.saturating_sub(penalty);
        }
        let score = *slot;
        scores.push(score);
        if score >= layer.threshold {
            *slot = slot.saturating_sub(layer.threshold);
            if post < inhib_start {
                active.push(post);
            }
        }
    }
    (active, scores, potentials)
}

#[test]
fn aligned_lines_are_cache_line_isolated() {
    assert!(std::mem::align_of::<WeightLine>() >= 64);
    assert!(std::mem::align_of::<PotentialLine>() >= 64);
    assert!(std::mem::align_of::<SynapseShard>() >= 64);
    assert_eq!(std::mem::size_of::<WeightLine>(), 64);
    assert_eq!(std::mem::size_of::<PotentialLine>(), 128);
}

#[test]
fn parallel_axis_wave_runs_all_seven_axes() {
    let state = token_state(7, "fn");
    let waves = parallel_axis_wave(&state, &state);
    assert_eq!(waves.len(), AXES);
    for (axis, wave) in waves.iter().enumerate() {
        assert_eq!(wave.axis, axis);
        let plane = state.planes[axis];
        assert_eq!(wave.spikes, plane.count());
        assert_eq!(wave.resonance, plane.resonance(&plane));
        assert_eq!(wave.galois, gf_mul(plane, plane));
        let expected: AxisWave = axis_wave(axis, &state, &state);
        assert_eq!(*wave, expected);
    }
}

#[test]
fn parallel_tropical_resonance_matches_sequential_fold() {
    let values: Vec<i16> = (0..200)
        .map(|index| i16::try_from((index * 37) % 101 - 50).unwrap_or(0))
        .collect();
    let mut expected = Tropical::zero();
    for (index, &value) in values.iter().enumerate() {
        let scale = Tropical::new(i64::try_from(index + 1).unwrap_or(1));
        expected = expected.join(Tropical::new(i64::from(value)).times(scale));
    }
    assert_eq!(parallel_tropical_resonance(&values), expected);
}

#[test]
fn parallel_layer_step_matches_sequential_reference() {
    let mut parallel = SnnLayer::new(64, 130, 42);
    let mut reference = parallel.clone();
    for post in 0..130 {
        let value = i16::try_from((post * 37) % 120 + 20).unwrap_or(0);
        parallel.potentials[post] = value;
        reference.potentials[post] = value;
    }
    for post in 120..130 {
        parallel.potentials[post] = 90;
        reference.potentials[post] = 90;
    }
    let pre = [0_usize, 1, 5, 7, 12, 31, 63];
    let mask = ActiveMask::from_indices(64, &pre);
    let (post_mask, scores) = parallel_layer_step(&mut parallel, &mask);
    let (active, expected_scores, expected_potentials) = sequential_step(&reference, &pre);
    assert_eq!(scores, expected_scores);
    assert_eq!(post_mask.to_indices(), active);
    let potentials: Vec<i16> = parallel.potentials.iter().collect();
    assert_eq!(potentials, expected_potentials);
}

#[test]
fn parallel_layer_step_skips_silent_mask() {
    let mut layer = SnnLayer::new(32, 64, 7);
    layer.threshold = 200;
    layer.potentials[0] = 100;
    let (mask, scores) = parallel_layer_step(&mut layer, &ActiveMask::new(32));
    assert!(mask.is_empty());
    assert_eq!(scores.first().copied(), Some(75));
}

#[test]
fn parallel_stdp_and_dual_match_shards() {
    let mut core = SnnCore::with_sizes(&[8, 8]);
    let before: Vec<i8> = core.layers[0].weights.iter().collect();
    let trace = SpikeTrace {
        layers: vec![LayerTrace {
            pre: vec![0, 1, 2],
            post: vec![3, 4],
        }],
    };
    let report = parallel_apply_trace(&mut core, &trace, 1, 64);
    assert_eq!(report.updates, 6);
    assert_eq!(report.dual_slope, 6);
    for pre in 0..8 {
        for post in 0..8 {
            let index = pre * 8 + post;
            let old = i64::from(before[index]);
            let expected = if pre <= 2 && (post == 3 || post == 4) {
                i8::try_from((old + 1).clamp(-64, 64)).unwrap_or(0)
            } else {
                before[index]
            };
            assert_eq!(core.layers[0].weights.get(index), Some(expected));
        }
    }
}

#[test]
fn parallel_reinforce_target_moves_target_and_predicted() {
    let mut core = SnnCore::with_sizes(&[8, 8]);
    let layer = &mut core.layers[0];
    let before: Vec<i8> = layer.weights.iter().collect();
    let trace = LayerTrace {
        pre: vec![0, 1],
        post: vec![2],
    };
    let report = parallel_reinforce_target(layer, &trace, 4, 5, 2, 64);
    assert_eq!(report.updates, 4);
    assert_eq!(report.dual_slope, 8);
    for pre in 0..8 {
        for post in 0..8 {
            let index = pre * 8 + post;
            let old = before[index];
            let expected = if pre <= 1 && post == 4 {
                old.saturating_add(2).clamp(-64, 64)
            } else if pre <= 1 && post == 5 {
                old.saturating_sub(2).clamp(-64, 64)
            } else {
                old
            };
            assert_eq!(layer.weights.get(index), Some(expected));
        }
    }
}

#[test]
fn synapse_batch_covers_ten_million_synapses() {
    let core = SnnCore::new();
    let batch = build_synapse_batch(&core);
    assert_eq!(batch.synapses, core.synapse_count());
    assert!(batch.synapses >= 9_000_000);
    assert!(batch.lanes.saturating_mul(64) >= batch.synapses);
    assert_eq!(batch.lanes, batch.popc_input.len());
    assert_eq!(batch.tropical_left.len(), batch.lanes);
    assert_eq!(batch.dual_threshold.len(), batch.lanes);
    assert_eq!(batch.gf_lanes, batch.lanes / 4);
    assert_eq!(batch.lanes % 4, 0);
    let aggregate = parallel_cpu_aggregate(&batch);
    assert_eq!(aggregate, batch.expected);
    assert_eq!(
        aggregate.dual_slope_sum,
        -i64::try_from(batch.lanes).unwrap_or(0)
    );
}

#[test]
fn synapse_batch_handles_small_layers_and_padding() {
    let core = SnnCore::with_sizes(&[16, 17]);
    let batch = build_synapse_batch(&core);
    assert_eq!(batch.synapses, 16 * 17);
    assert!(batch.lanes >= 16);
    assert_eq!(batch.lanes % 4, 0);
    assert_eq!(batch.gf_lanes, batch.lanes / 4);
    let aggregate = parallel_cpu_aggregate(&batch);
    assert_eq!(aggregate, batch.expected);
    assert!(aggregate.popc_sum >= 0);
    assert!(aggregate.popc_sum <= i64::try_from(batch.synapses).unwrap_or(0));
    let mut state = SpikeState7D::empty();
    state.insert(0, 3);
    let waves = parallel_axis_wave(&state, &state);
    assert_eq!(waves.len(), AXES);
}
