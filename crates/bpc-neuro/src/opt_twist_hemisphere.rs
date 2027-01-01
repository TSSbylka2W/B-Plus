use crate::lobes::LobeKind;
use crate::lsh_embed7d::project_vector;
use crate::opt_twist_graph::{EDGE_KINDS, GraphFeatures};
use crate::spike7d::{AXES, SpikeState7D};
use crate::state_conditioning::STATE_PREFIX_SEED;

pub const KNOB_COUNT: usize = 10;
pub const MAX_CHOICES: usize = 6;
pub const BUCKETS: usize = 8;
pub const CHOICE_COUNTS: [usize; KNOB_COUNT] = [2, 2, 2, 5, 5, 6, 4, 2, 2, 2];
pub const DEFAULT_CHOICES: [usize; KNOB_COUNT] = [0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
const AXES_SQUARED: usize = AXES * AXES;
pub const FLAT_LEN: usize = KNOB_COUNT * MAX_CHOICES * AXES
    + KNOB_COUNT * MAX_CHOICES * 2
    + AXES
    + 1
    + AXES_SQUARED
    + EDGE_KINDS * AXES
    + BUCKETS * 2;

const INIT_SEED: u64 = 0x4f50_5448_4500_0001;
const BASIS_SEED: u64 = 0x9e37_79b9_7f4a_7c15;
const NODE_SEED: u64 = 0x4e4f_4445_0000_0001;
pub const UNKNOWN_ERROR: f32 = 999.0;

#[derive(Clone, Debug, Default)]
pub struct Decision {
    pub choices: [usize; KNOB_COUNT],
    pub probs: [[f32; MAX_CHOICES]; KNOB_COUNT],
    pub callosum: [f32; AXES],
    pub energy: [f32; AXES],
    pub attn: [f32; AXES],
}

pub struct OptHemisphere {
    pub(crate) policy: [[[f32; AXES]; MAX_CHOICES]; KNOB_COUNT],
    pub(crate) bias: [[f32; MAX_CHOICES]; KNOB_COUNT],
    pub(crate) value_choice: [[f32; MAX_CHOICES]; KNOB_COUNT],
    pub(crate) value_axes: [f32; AXES],
    pub(crate) value_bias: f32,
    pub(crate) callosum: [[f32; AXES]; AXES],
    pub(crate) edge_attn: [[f32; AXES]; EDGE_KINDS],
    pub(crate) bucket_err: [f32; BUCKETS],
    pub(crate) bucket_seen: [f32; BUCKETS],
    pub(crate) steps: u64,
}

fn mix64(mut value: u64) -> u64 {
    value = value.wrapping_add(BASIS_SEED);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn noise(seed: u64, k: usize, c: usize, a: usize) -> f32 {
    let packed = (u64::try_from(k).unwrap_or(0) << 16)
        ^ (u64::try_from(c).unwrap_or(0) << 8)
        ^ u64::try_from(a).unwrap_or(0);
    let top = u16::try_from(mix64(seed ^ packed) >> 48).unwrap_or(0);
    f32::from(top) / 65536.0
}

pub fn opt_input_state(features: &[f32]) -> SpikeState7D {
    let seed = STATE_PREFIX_SEED ^ LobeKind::Opt.seed();
    project_vector(features, seed)
}

pub fn opt_node_state(features: &[f32]) -> SpikeState7D {
    let seed = STATE_PREFIX_SEED ^ LobeKind::Opt.seed() ^ NODE_SEED;
    project_vector(features, seed)
}

fn softmax(row: &[f32; MAX_CHOICES], count: usize, temperature: f32) -> [f32; MAX_CHOICES] {
    let temp = temperature.max(0.05);
    let limit = count.min(MAX_CHOICES);
    let top = row
        .iter()
        .take(limit)
        .fold(f32::NEG_INFINITY, |best, &value| best.max(value));
    let mut probs = [0.0_f32; MAX_CHOICES];
    let mut sum = 0.0_f32;
    for (slot, &logit) in probs.iter_mut().zip(row.iter().take(limit)) {
        let value = ((logit - top) / temp).clamp(-60.0, 60.0);
        *slot = value.exp();
        sum += *slot;
    }
    if sum > 0.0 {
        for slot in probs.iter_mut().take(limit) {
            *slot /= sum;
        }
    }
    probs
}

impl OptHemisphere {
    pub fn seeded() -> Self {
        let policy = std::array::from_fn(|k| {
            std::array::from_fn(|c| {
                std::array::from_fn(|a| (noise(INIT_SEED, k, c, a) - 0.5) * 0.08)
            })
        });
        let mut bias = [[0.0_f32; MAX_CHOICES]; KNOB_COUNT];
        for k in 0..KNOB_COUNT {
            if let (Some(row), Some(&default)) = (bias.get_mut(k), DEFAULT_CHOICES.get(k))
                && let Some(cell) = row.get_mut(default)
            {
                *cell = 0.9;
            }
        }
        let callosum = std::array::from_fn(|row| {
            std::array::from_fn(|col| {
                if row == col {
                    1.0
                } else {
                    (noise(INIT_SEED ^ BASIS_SEED, row, col, 0) - 0.5) * 0.04
                }
            })
        });
        let edge_attn = std::array::from_fn(|kind| {
            std::array::from_fn(|axis| (noise(INIT_SEED ^ NODE_SEED, kind, axis, 2) - 0.5) * 0.08)
        });
        Self {
            policy,
            bias,
            value_choice: [[0.0_f32; MAX_CHOICES]; KNOB_COUNT],
            value_axes: [0.0_f32; AXES],
            value_bias: 0.0,
            callosum,
            edge_attn,
            bucket_err: [UNKNOWN_ERROR; BUCKETS],
            bucket_seen: [0.0_f32; BUCKETS],
            steps: 0,
        }
    }

    pub fn steps(&self) -> u64 {
        self.steps
    }

    pub fn energy(state: &SpikeState7D) -> [f32; AXES] {
        std::array::from_fn(|axis| {
            let bits = state.planes.get(axis).map_or(0, |plane| plane.count());
            let clamped = u16::try_from(bits.min(256)).unwrap_or(256);
            f32::from(clamped) / 256.0
        })
    }

    pub fn logits(&self, callosum: &[f32; AXES]) -> [[f32; MAX_CHOICES]; KNOB_COUNT] {
        let mut out = [[0.0_f32; MAX_CHOICES]; KNOB_COUNT];
        for k in 0..KNOB_COUNT {
            let count = CHOICE_COUNTS[k].min(MAX_CHOICES);
            for c in 0..count {
                let dot = (0..AXES)
                    .map(|a| self.policy[k][c][a] * callosum[a])
                    .sum::<f32>();
                out[k][c] = dot + self.bias[k][c];
            }
        }
        out
    }

    pub fn sample(&self, features: &GraphFeatures, temperature: f32, rng: &mut Lcg) -> Decision {
        let (energy, callosum) = self.forward(features);
        let attn = energy;
        let logits = self.logits(&callosum);
        let mut choices = [0_usize; KNOB_COUNT];
        let mut probs = [[0.0_f32; MAX_CHOICES]; KNOB_COUNT];
        for k in 0..KNOB_COUNT {
            let count = CHOICE_COUNTS[k].min(MAX_CHOICES);
            let row = softmax(&logits[k], count, temperature);
            probs[k] = row;
            let target = rng.unit();
            let mut acc = 0.0_f32;
            let mut picked = count.saturating_sub(1);
            for (c, &prob) in row.iter().take(count).enumerate() {
                acc += prob;
                if target <= acc {
                    picked = c;
                    break;
                }
            }
            choices[k] = picked;
        }
        Decision {
            choices,
            probs,
            callosum,
            energy,
            attn,
        }
    }

    pub fn trace(&self, features: &GraphFeatures, choices: &[usize; KNOB_COUNT]) -> Decision {
        let (energy, callosum) = self.forward(features);
        let attn = energy;
        let logits = self.logits(&callosum);
        let mut probs = [[0.0_f32; MAX_CHOICES]; KNOB_COUNT];
        let mut clamped = [0_usize; KNOB_COUNT];
        for k in 0..KNOB_COUNT {
            let count = CHOICE_COUNTS[k].min(MAX_CHOICES);
            probs[k] = softmax(&logits[k], count, 1.0);
            clamped[k] = choices[k].min(count.saturating_sub(1));
        }
        Decision {
            choices: clamped,
            probs,
            callosum,
            energy,
            attn,
        }
    }

    pub fn value(&self, decision: &Decision) -> f32 {
        let mut total = self.value_bias;
        for (weight, input) in self.value_axes.iter().zip(decision.callosum.iter()) {
            total = weight.mul_add(*input, total);
        }
        for k in 0..KNOB_COUNT {
            let c = decision.choices[k].min(MAX_CHOICES.saturating_sub(1));
            total += self.value_choice[k][c];
        }
        total
    }

    pub fn flatten(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(FLAT_LEN);
        for plane in &self.policy {
            for row in plane {
                out.extend_from_slice(row);
            }
        }
        for row in &self.bias {
            out.extend_from_slice(row);
        }
        for row in &self.value_choice {
            out.extend_from_slice(row);
        }
        out.extend_from_slice(&self.value_axes);
        out.push(self.value_bias);
        for row in &self.callosum {
            out.extend_from_slice(row);
        }
        for row in &self.edge_attn {
            out.extend_from_slice(row);
        }
        out.extend_from_slice(&self.bucket_err);
        out.extend_from_slice(&self.bucket_seen);
        out
    }

    pub fn restore(&mut self, data: &[f32]) -> bool {
        if data.len() != FLAT_LEN {
            return false;
        }
        let mut iter = data.iter().copied();
        for plane in &mut self.policy {
            for row in plane.iter_mut() {
                for cell in row.iter_mut() {
                    *cell = iter.next().unwrap_or(0.0);
                }
            }
        }
        for row in &mut self.bias {
            for cell in row.iter_mut() {
                *cell = iter.next().unwrap_or(0.0);
            }
        }
        for row in &mut self.value_choice {
            for cell in row.iter_mut() {
                *cell = iter.next().unwrap_or(0.0);
            }
        }
        for cell in &mut self.value_axes {
            *cell = iter.next().unwrap_or(0.0);
        }
        self.value_bias = iter.next().unwrap_or(0.0);
        for row in &mut self.callosum {
            for cell in row.iter_mut() {
                *cell = iter.next().unwrap_or(0.0);
            }
        }
        for row in &mut self.edge_attn {
            for cell in row.iter_mut() {
                *cell = iter.next().unwrap_or(0.0);
            }
        }
        for cell in &mut self.bucket_err {
            *cell = iter.next().unwrap_or(UNKNOWN_ERROR);
        }
        for cell in &mut self.bucket_seen {
            *cell = iter.next().unwrap_or(0.0);
        }
        true
    }
}
mod opt_twist_hemisphere_ext;
pub use self::opt_twist_hemisphere_ext::*;
