use crate::aligned_weights::SynapseShard;
use crate::dual::{Dual, lif_threshold_margin};
use crate::snn_core::{LayerTrace, SnnCore, SnnLayer, SpikeTrace};
use crate::stdp::MAX_PAIRS_PER_LAYER;
use std::thread;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ParallelUpdate {
    pub updates: u64,
    pub dual_slope: i64,
}

fn worker_count(tasks: usize) -> usize {
    let available = thread::available_parallelism().map_or(1, |value| value.get());
    available.min(tasks.max(1)).max(1)
}

fn chunk_size(tasks: usize, workers: usize) -> usize {
    tasks.div_ceil(workers.max(1)).max(1)
}

fn clamp_weight(current: i16, delta: i16, limit: i16) -> i16 {
    let bound = limit.abs().min(i16::from(i8::MAX));
    current.saturating_add(delta).clamp(-bound, bound)
}

fn shard_contains(shard: &SynapseShard, post: usize) -> bool {
    post >= shard.start && post < shard.start.saturating_add(shard.len)
}

fn post_margin(
    shard: &SynapseShard,
    trace_pre: &[usize],
    local: usize,
    delta: i16,
    threshold: i16,
) -> Dual {
    let mut potential = Dual::constant(0);
    for &pre in trace_pre {
        if let Some(weight) = shard.weight(pre, local) {
            potential = potential.plus(Dual::new(i64::from(weight), i64::from(delta)));
        }
    }
    lif_threshold_margin(potential, Dual::constant(i64::from(threshold)))
}

fn apply_shard(
    shard: &mut SynapseShard,
    pairs: &[(usize, usize)],
    trace_pre: &[usize],
    trace_post: &[usize],
    delta: i16,
    limit: i16,
    threshold: i16,
) -> ParallelUpdate {
    let mut out = ParallelUpdate::default();
    for &(pre, post) in pairs {
        if !shard_contains(shard, post) {
            continue;
        }
        let local = post.saturating_sub(shard.start);
        let Some(current) = shard.weight(pre, local) else {
            continue;
        };
        let updated = clamp_weight(i16::from(current), delta, limit);
        let Ok(value) = i8::try_from(updated) else {
            continue;
        };
        if shard.set_weight(pre, local, value) {
            out.updates = out.updates.saturating_add(1);
        }
    }
    for &post in trace_post {
        if !shard_contains(shard, post) {
            continue;
        }
        let local = post.saturating_sub(shard.start);
        let margin = post_margin(shard, trace_pre, local, delta, threshold);
        out.dual_slope = out.dual_slope.saturating_add(margin.slope);
    }
    out
}

pub fn parallel_apply_trace(
    core: &mut SnnCore,
    trace: &SpikeTrace,
    delta: i16,
    limit: i16,
) -> ParallelUpdate {
    let mut total = ParallelUpdate::default();
    for (layer, layer_trace) in core.layers.iter_mut().zip(trace.layers.iter()) {
        let part = parallel_apply_layer(layer, layer_trace, delta, limit);
        total.updates = total.updates.saturating_add(part.updates);
        total.dual_slope = total.dual_slope.saturating_add(part.dual_slope);
    }
    total
}

fn collect_pairs(trace: &LayerTrace) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    'outer: for &pre in &trace.pre {
        for &post in &trace.post {
            if pairs.len() >= MAX_PAIRS_PER_LAYER {
                break 'outer;
            }
            pairs.push((pre, post));
        }
    }
    pairs
}

fn parallel_apply_layer(
    layer: &mut SnnLayer,
    trace: &LayerTrace,
    delta: i16,
    limit: i16,
) -> ParallelUpdate {
    let pairs = collect_pairs(trace);
    let threshold = layer.threshold;
    let count = layer.weights.shards().len();
    if count == 0 {
        return ParallelUpdate::default();
    }
    let workers = worker_count(count);
    let chunk = chunk_size(count, workers);
    let pair_slice = pairs.as_slice();
    let trace_pre = trace.pre.as_slice();
    let trace_post = trace.post.as_slice();
    thread::scope(|scope| {
        let mut handles = Vec::new();
        for shard_chunk in layer.weights.shards_mut().chunks_mut(chunk) {
            handles.push(scope.spawn(move || {
                let mut acc = ParallelUpdate::default();
                for shard in shard_chunk {
                    let part = apply_shard(
                        shard, pair_slice, trace_pre, trace_post, delta, limit, threshold,
                    );
                    acc.updates = acc.updates.saturating_add(part.updates);
                    acc.dual_slope = acc.dual_slope.saturating_add(part.dual_slope);
                }
                acc
            }));
        }
        let mut total = ParallelUpdate::default();
        for handle in handles {
            if let Ok(part) = handle.join() {
                total.updates = total.updates.saturating_add(part.updates);
                total.dual_slope = total.dual_slope.saturating_add(part.dual_slope);
            }
        }
        total
    })
}

fn reinforce_shard(
    shard: &mut SynapseShard,
    trace: &LayerTrace,
    target: usize,
    predicted: usize,
    delta: i16,
    limit: i16,
    threshold: i16,
) -> ParallelUpdate {
    let mut out = ParallelUpdate::default();
    for &pre in trace.pre.iter().take(MAX_PAIRS_PER_LAYER) {
        for (post, change) in [(target, delta), (predicted, delta.saturating_neg())] {
            if predicted == target && post == predicted {
                continue;
            }
            if !shard_contains(shard, post) {
                continue;
            }
            let local = post.saturating_sub(shard.start);
            let Some(current) = shard.weight(pre, local) else {
                continue;
            };
            let updated = clamp_weight(i16::from(current), change, limit);
            if let Ok(value) = i8::try_from(updated)
                && shard.set_weight(pre, local, value)
            {
                out.updates = out.updates.saturating_add(1);
            }
        }
    }
    if shard_contains(shard, target) {
        let local = target.saturating_sub(shard.start);
        let margin = post_margin(shard, &trace.pre, local, delta, threshold);
        out.dual_slope = out.dual_slope.saturating_add(margin.slope);
    }
    if shard_contains(shard, predicted) {
        let local = predicted.saturating_sub(shard.start);
        let margin = post_margin(shard, &trace.pre, local, delta.saturating_neg(), threshold);
        out.dual_slope = out.dual_slope.saturating_sub(margin.slope);
    }
    out
}

pub fn parallel_reinforce_target(
    layer: &mut SnnLayer,
    trace: &LayerTrace,
    target: usize,
    predicted: usize,
    delta: i16,
    limit: i16,
) -> ParallelUpdate {
    let threshold = layer.threshold;
    let count = layer.weights.shards().len();
    if count == 0 {
        return ParallelUpdate::default();
    }
    let workers = worker_count(count);
    let chunk = chunk_size(count, workers);
    thread::scope(|scope| {
        let mut handles = Vec::new();
        for shard_chunk in layer.weights.shards_mut().chunks_mut(chunk) {
            handles.push(scope.spawn(move || {
                let mut acc = ParallelUpdate::default();
                for shard in shard_chunk {
                    let part =
                        reinforce_shard(shard, trace, target, predicted, delta, limit, threshold);
                    acc.updates = acc.updates.saturating_add(part.updates);
                    acc.dual_slope = acc.dual_slope.saturating_add(part.dual_slope);
                }
                acc
            }));
        }
        let mut total = ParallelUpdate::default();
        for handle in handles {
            if let Ok(part) = handle.join() {
                total.updates = total.updates.saturating_add(part.updates);
                total.dual_slope = total.dual_slope.saturating_add(part.dual_slope);
            }
        }
        total
    })
}
