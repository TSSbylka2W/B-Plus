use super::{
    BUCKETS, Decision, EDGE_KINDS, OptHemisphere, UNKNOWN_ERROR, opt_input_state, opt_node_state,
};
use crate::opt_twist_graph::GraphFeatures;
use crate::spike7d::AXES;

pub struct Lcg {
    state: u64,
}

impl Lcg {
    pub fn new(seed: u64) -> Self {
        Self { state: seed | 1 }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.state >> 33
    }

    pub fn unit(&mut self) -> f32 {
        let top = self.next_u64() & 0xffff;
        f32::from(u16::try_from(top).unwrap_or(0)) / 65536.0
    }
}

pub fn graph_bucket(features: &[f32]) -> usize {
    let depth = features.get(3).copied().unwrap_or(0.0);
    let branches = features.get(15).copied().unwrap_or(0.0);
    let vectors = features.get(12).copied().unwrap_or(0.0);
    let looped = features.get(4).copied().unwrap_or(0.0);
    let mut bucket = 0_usize;
    if depth > 0.5 {
        bucket |= 1;
    }
    if branches > 0.1 {
        bucket |= 2;
    }
    if vectors > 0.05 {
        bucket |= 4;
    }
    if bucket == 0 && looped > 0.5 {
        bucket = 1;
    }
    bucket & (BUCKETS - 1)
}

impl OptHemisphere {
    pub fn note_bucket_error(&mut self, bucket: usize, decision: &Decision, reward: i64) {
        let actual = f32::from(i16::try_from(reward.clamp(-30_000, 30_000)).unwrap_or(0));
        let diff = (actual - self.value(decision)).abs();
        let Some(seen) = self.bucket_seen.get_mut(bucket) else {
            return;
        };
        let Some(err) = self.bucket_err.get_mut(bucket) else {
            return;
        };
        *seen += 1.0;
        *err = if *seen <= 1.0 {
            diff
        } else {
            err.mul_add(0.8, diff * 0.2)
        };
    }

    pub fn bucket_error(&self, bucket: usize) -> f32 {
        self.bucket_err
            .get(bucket)
            .copied()
            .unwrap_or(UNKNOWN_ERROR)
    }

    pub fn bucket_samples(&self, bucket: usize) -> f32 {
        self.bucket_seen.get(bucket).copied().unwrap_or(0.0)
    }

    pub fn forward(&self, graph: &GraphFeatures) -> ([f32; AXES], [f32; AXES]) {
        let global_energy = Self::energy(&opt_input_state(&graph.global));
        let node_count = graph.nodes.len().min(64);
        let mut energies = Vec::with_capacity(node_count);
        for node in graph.nodes.iter().take(node_count) {
            energies.push(Self::energy(&opt_node_state(&node.features)));
        }
        let attn_ctx = self.attention_pool(graph, &energies, node_count);
        let energy = std::array::from_fn(|axis| global_energy[axis].midpoint(attn_ctx[axis]));
        let callosum = std::array::from_fn(|row| {
            (0..AXES)
                .map(|col| self.callosum[row][col] * energy[col])
                .sum::<f32>()
        });
        (energy, callosum)
    }

    pub fn attention_pool(
        &self,
        graph: &GraphFeatures,
        energies: &[[f32; AXES]],
        node_count: usize,
    ) -> [f32; AXES] {
        let mut pooled = [0.0_f32; AXES];
        if node_count == 0 {
            return pooled;
        }
        let mut ctx = vec![[0.0_f32; AXES]; node_count];
        let mut mass = vec![0.0_f32; node_count];
        for edge in &graph.edges {
            if edge.from >= node_count || edge.to >= node_count {
                continue;
            }
            let Some(from) = energies.get(edge.from) else {
                continue;
            };
            let Some(to) = energies.get(edge.to) else {
                continue;
            };
            let kind = edge.kind.min(EDGE_KINDS.saturating_sub(1));
            let score = self.edge_score(kind, from, to, edge.weight);
            if let Some(slot) = ctx.get_mut(edge.from) {
                for axis in 0..AXES {
                    slot[axis] = score.mul_add(to[axis], slot[axis]);
                }
            }
            if let Some(cell) = mass.get_mut(edge.from) {
                *cell += score;
            }
            if let Some(slot) = ctx.get_mut(edge.to) {
                for axis in 0..AXES {
                    slot[axis] = score.mul_add(from[axis], slot[axis]);
                }
            }
            if let Some(cell) = mass.get_mut(edge.to) {
                *cell += score;
            }
        }
        let mut total = 0.0_f32;
        for (index, ctx_row) in ctx.iter().enumerate().take(node_count) {
            let Some(node) = graph.nodes.get(index) else {
                continue;
            };
            let hot = node.hot.clamp(0.0, 8.0) + 1.0;
            let denom = (0.8 + mass.get(index).copied().unwrap_or(0.0)).max(0.01);
            let self_part = energies.get(index).copied().unwrap_or([0.0; AXES]);
            let scale = hot / denom;
            for axis in 0..AXES {
                let inner = self_part[axis].mul_add(0.8, ctx_row[axis]);
                pooled[axis] = scale.mul_add(inner, pooled[axis]);
            }
            total += hot;
        }
        if total > 0.0 {
            for slot in &mut pooled {
                *slot /= total;
            }
        }
        pooled
    }

    fn edge_score(&self, kind: usize, from: &[f32; AXES], to: &[f32; AXES], weight: f32) -> f32 {
        let priors = [0.35_f32, 0.8_f32, 0.5_f32];
        let prior = priors.get(kind).copied().unwrap_or(0.4);
        let row = self.edge_attn.get(kind).copied().unwrap_or([0.0; AXES]);
        let dot = (0..AXES)
            .map(|axis| row[axis] * (from[axis] * to[axis]))
            .sum::<f32>();
        let bias = (weight - 1.0).mul_add(0.5, prior);
        dot.mul_add(2.0, bias).clamp(-4.0, 4.0).exp()
    }
}
