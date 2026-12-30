use crate::snn_core::{SnnCore, SnnLayer};
use std::thread;

pub const SYNAPSES_PER_LANE: usize = 64;
pub const GF_WORDS: usize = 4;
pub const GF_REDUCTION: u64 = 0x425;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BatchAggregate {
    pub popc_sum: i64,
    pub tropical_sum: i64,
    pub dual_margin_sum: i64,
    pub dual_slope_sum: i64,
    pub gf_checksum: u64,
}

#[derive(Clone, Debug, Default)]
pub struct SynapseBatch {
    pub lanes: usize,
    pub synapses: usize,
    pub gf_lanes: usize,
    pub popc_input: Vec<u64>,
    pub tropical_left: Vec<i64>,
    pub tropical_right: Vec<i64>,
    pub dual_potential: Vec<i64>,
    pub dual_threshold: Vec<i64>,
    pub expected: BatchAggregate,
}

struct LayerLanes {
    popc_input: Vec<u64>,
    tropical_left: Vec<i64>,
    tropical_right: Vec<i64>,
    dual_potential: Vec<i64>,
    dual_threshold: Vec<i64>,
    synapses: usize,
}

fn layer_lanes(layer: &SnnLayer) -> LayerLanes {
    let threshold = i64::from(layer.threshold);
    let inputs = layer.weights.inputs();
    let mut out = LayerLanes {
        popc_input: Vec::new(),
        tropical_left: Vec::new(),
        tropical_right: Vec::new(),
        dual_potential: Vec::new(),
        dual_threshold: Vec::new(),
        synapses: 0,
    };
    for shard in layer.weights.shards() {
        let len = shard.len.min(SYNAPSES_PER_LANE);
        for pre in 0..inputs {
            let Some(line) = shard.line(pre) else {
                continue;
            };
            let mut mask = 0_u64;
            let mut sum = 0_i64;
            let mut abs_sum = 0_i64;
            for (local, &weight) in line.values().iter().take(len).enumerate() {
                let value = i64::from(weight);
                sum = sum.saturating_add(value);
                abs_sum = abs_sum.saturating_add(value.saturating_abs());
                if weight > 0 {
                    mask |= 1_u64 << (local % 64);
                }
            }
            out.popc_input.push(mask);
            out.tropical_left.push(sum);
            out.tropical_right.push(abs_sum);
            out.dual_potential.push(sum);
            out.dual_threshold.push(threshold);
            out.synapses = out.synapses.saturating_add(len);
        }
    }
    out
}

fn fold_elements(batch: &SynapseBatch, start: usize, count: usize) -> BatchAggregate {
    let mut out = BatchAggregate::default();
    for element in start..start.saturating_add(count) {
        let base = element.saturating_mul(GF_WORDS);
        let mut words = [0_u64; GF_WORDS];
        for (offset, slot) in words.iter_mut().enumerate() {
            *slot = batch
                .popc_input
                .get(base.saturating_add(offset))
                .copied()
                .unwrap_or(0);
            out.popc_sum = out.popc_sum.saturating_add(i64::from(slot.count_ones()));
        }
        for lane in base..base.saturating_add(GF_WORDS) {
            let left = batch.tropical_left.get(lane).copied().unwrap_or(0);
            let right = batch.tropical_right.get(lane).copied().unwrap_or(0);
            out.tropical_sum = out.tropical_sum.saturating_add(left.max(right));
            let potential = batch.dual_potential.get(lane).copied().unwrap_or(0);
            let threshold = batch.dual_threshold.get(lane).copied().unwrap_or(0);
            out.dual_margin_sum = out
                .dual_margin_sum
                .saturating_add(potential.saturating_sub(threshold));
            out.dual_slope_sum = out.dual_slope_sum.saturating_sub(1);
        }
        let carry = words[3] >> 63;
        let mask = carry.wrapping_neg();
        let first = (words[0] << 1) ^ (GF_REDUCTION & mask);
        let second = (words[1] << 1) | (words[0] >> 63);
        let third = (words[2] << 1) | (words[1] >> 63);
        let fourth = (words[3] << 1) | (words[2] >> 63);
        out.gf_checksum ^= first ^ second ^ third ^ fourth;
    }
    out
}

pub fn parallel_cpu_aggregate(batch: &SynapseBatch) -> BatchAggregate {
    let elements = batch.gf_lanes;
    if elements == 0 {
        return BatchAggregate::default();
    }
    let available = thread::available_parallelism().map_or(1, |value| value.get());
    let workers = available.min(elements).max(1);
    let chunk = elements.div_ceil(workers).max(1);
    thread::scope(|scope| {
        let mut handles = Vec::new();
        let mut start = 0_usize;
        while start < elements {
            let count = chunk.min(elements.saturating_sub(start));
            handles.push(scope.spawn(move || fold_elements(batch, start, count)));
            start = start.saturating_add(count);
        }
        let mut total = BatchAggregate::default();
        for handle in handles {
            if let Ok(part) = handle.join() {
                total.popc_sum = total.popc_sum.saturating_add(part.popc_sum);
                total.tropical_sum = total.tropical_sum.saturating_add(part.tropical_sum);
                total.dual_margin_sum = total.dual_margin_sum.saturating_add(part.dual_margin_sum);
                total.dual_slope_sum = total.dual_slope_sum.saturating_add(part.dual_slope_sum);
                total.gf_checksum ^= part.gf_checksum;
            }
        }
        total
    })
}

pub fn build_synapse_batch(core: &SnnCore) -> SynapseBatch {
    let layers = thread::scope(|scope| {
        let mut handles = Vec::with_capacity(core.layers.len());
        for layer in &core.layers {
            handles.push(scope.spawn(move || layer_lanes(layer)));
        }
        let mut out = Vec::with_capacity(core.layers.len());
        for handle in handles {
            if let Ok(part) = handle.join() {
                out.push(part);
            }
        }
        out
    });
    let mut batch = SynapseBatch::default();
    for part in layers {
        batch.popc_input.extend(part.popc_input);
        batch.tropical_left.extend(part.tropical_left);
        batch.tropical_right.extend(part.tropical_right);
        batch.dual_potential.extend(part.dual_potential);
        batch.dual_threshold.extend(part.dual_threshold);
        batch.synapses = batch.synapses.saturating_add(part.synapses);
    }
    while batch.popc_input.len() % GF_WORDS != 0 {
        batch.popc_input.push(0);
        batch.tropical_left.push(0);
        batch.tropical_right.push(0);
        batch.dual_potential.push(0);
        batch.dual_threshold.push(0);
    }
    batch.lanes = batch.popc_input.len();
    batch.gf_lanes = batch.lanes / GF_WORDS;
    batch.expected = parallel_cpu_aggregate(&batch);
    batch
}
