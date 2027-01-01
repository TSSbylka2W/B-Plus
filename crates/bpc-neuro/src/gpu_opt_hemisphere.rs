use crate::lobes::LobeKind;
use crate::lsh_embed7d::project_vector;
use crate::opt_twist_hemisphere::Lcg;
use crate::spike7d::{AXES, SpikeState7D};
use crate::state_conditioning::STATE_PREFIX_SEED;

pub const GPU_KNOB_COUNT: usize = 4;
pub const GPU_MAX_CHOICES: usize = 4;
pub const GPU_CHOICE_COUNTS: [usize; GPU_KNOB_COUNT] = [4, 2, 2, 3];
pub const GPU_DEFAULT_CHOICES: [usize; GPU_KNOB_COUNT] = [0, 0, 0, 0];
pub const WORKGROUP_SIZES: [u32; 4] = [64, 128, 256, 512];
pub const GPU_UNROLLS: [u32; 3] = [1, 2, 4];
pub const GPU_FLAT_LEN: usize = GPU_KNOB_COUNT * GPU_MAX_CHOICES * AXES
    + GPU_KNOB_COUNT * GPU_MAX_CHOICES * 2
    + AXES
    + 1;

const GPU_SEED: u64 = 0x4750_5548_4500_0001;
const BASIS_SEED: u64 = 0x9e37_79b9_7f4a_7c15;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GpuKnobs {
    pub workgroup_size: u32,
    pub use_shared_mem: bool,
    pub coalesce_soa: bool,
    pub gpu_unroll: u32,
}

impl GpuKnobs {
    pub fn from_choices(choices: &[usize; GPU_KNOB_COUNT]) -> Self {
        let workgroup = choices.first().copied().unwrap_or(0);
        let shared = choices.get(1).copied().unwrap_or(0) == 1;
        let coalesce = choices.get(2).copied().unwrap_or(0) == 1;
        let unroll = choices.get(3).copied().unwrap_or(0);
        Self {
            workgroup_size: WORKGROUP_SIZES.get(workgroup).copied().unwrap_or(64),
            use_shared_mem: shared,
            coalesce_soa: coalesce,
            gpu_unroll: GPU_UNROLLS.get(unroll).copied().unwrap_or(1),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GpuDecision {
    pub choices: [usize; GPU_KNOB_COUNT],
    pub probs: [[f32; GPU_MAX_CHOICES]; GPU_KNOB_COUNT],
    pub energy: [f32; AXES],
    pub callosum: [f32; AXES],
}

impl GpuDecision {
    pub fn knobs(&self) -> GpuKnobs {
        GpuKnobs::from_choices(&self.choices)
    }
}

pub struct GpuOptHemisphere {
    pub(crate) policy: [[[f32; AXES]; GPU_MAX_CHOICES]; GPU_KNOB_COUNT],
    pub(crate) bias: [[f32; GPU_MAX_CHOICES]; GPU_KNOB_COUNT],
    pub(crate) value_choice: [[f32; GPU_MAX_CHOICES]; GPU_KNOB_COUNT],
    pub(crate) value_axes: [f32; AXES],
    pub(crate) value_bias: f32,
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

fn softmax(
    row: &[f32; GPU_MAX_CHOICES],
    count: usize,
    temperature: f32,
) -> [f32; GPU_MAX_CHOICES] {
    let temp = temperature.max(0.05);
    let limit = count.min(GPU_MAX_CHOICES);
    let top = row
        .iter()
        .take(limit)
        .fold(f32::NEG_INFINITY, |best, &value| best.max(value));
    let mut probs = [0.0_f32; GPU_MAX_CHOICES];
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

impl GpuOptHemisphere {
    pub fn seeded() -> Self {
        let policy = std::array::from_fn(|k| {
            std::array::from_fn(|c| {
                std::array::from_fn(|a| (noise(GPU_SEED, k, c, a) - 0.5) * 0.08)
            })
        });
        let mut bias = [[0.0_f32; GPU_MAX_CHOICES]; GPU_KNOB_COUNT];
        for k in 0..GPU_KNOB_COUNT {
            if let Some(row) = bias.get_mut(k)
                && let Some(cell) = row.first_mut()
            {
                *cell = 0.9;
            }
        }
        Self {
            policy,
            bias,
            value_choice: [[0.0_f32; GPU_MAX_CHOICES]; GPU_KNOB_COUNT],
            value_axes: [0.0_f32; AXES],
            value_bias: 0.0,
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

    pub fn feature_energy(features: &[f32]) -> [f32; AXES] {
        let seed = STATE_PREFIX_SEED ^ LobeKind::Opt.seed() ^ GPU_SEED;
        Self::energy(&project_vector(features, seed))
    }

    pub fn logits(&self, callosum: &[f32; AXES]) -> [[f32; GPU_MAX_CHOICES]; GPU_KNOB_COUNT] {
        let mut out = [[0.0_f32; GPU_MAX_CHOICES]; GPU_KNOB_COUNT];
        for k in 0..GPU_KNOB_COUNT {
            let count = GPU_CHOICE_COUNTS[k].min(GPU_MAX_CHOICES);
            for c in 0..count {
                let dot = (0..AXES)
                    .map(|a| self.policy[k][c][a] * callosum[a])
                    .sum::<f32>();
                out[k][c] = dot + self.bias[k][c];
            }
        }
        out
    }

    pub fn sample(&self, features: &[f32], temperature: f32, rng: &mut Lcg) -> GpuDecision {
        let energy = Self::feature_energy(features);
        let callosum = energy;
        let logits = self.logits(&callosum);
        let mut choices = [0_usize; GPU_KNOB_COUNT];
        let mut probs = [[0.0_f32; GPU_MAX_CHOICES]; GPU_KNOB_COUNT];
        for k in 0..GPU_KNOB_COUNT {
            let count = GPU_CHOICE_COUNTS[k].min(GPU_MAX_CHOICES);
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
        GpuDecision {
            choices,
            probs,
            energy,
            callosum,
        }
    }

    pub fn trace(&self, features: &[f32], choices: &[usize; GPU_KNOB_COUNT]) -> GpuDecision {
        let energy = Self::feature_energy(features);
        let callosum = energy;
        let logits = self.logits(&callosum);
        let mut probs = [[0.0_f32; GPU_MAX_CHOICES]; GPU_KNOB_COUNT];
        let mut clamped = [0_usize; GPU_KNOB_COUNT];
        for k in 0..GPU_KNOB_COUNT {
            let count = GPU_CHOICE_COUNTS[k].min(GPU_MAX_CHOICES);
            probs[k] = softmax(&logits[k], count, 1.0);
            clamped[k] = choices[k].min(count.saturating_sub(1));
        }
        GpuDecision {
            choices: clamped,
            probs,
            energy,
            callosum,
        }
    }

    pub fn value(&self, decision: &GpuDecision) -> f32 {
        let mut total = self.value_bias;
        for (weight, input) in self.value_axes.iter().zip(decision.callosum.iter()) {
            total = weight.mul_add(*input, total);
        }
        for k in 0..GPU_KNOB_COUNT {
            let c = decision.choices[k].min(GPU_MAX_CHOICES.saturating_sub(1));
            total += self.value_choice[k][c];
        }
        total
    }
}
mod gpu_opt_hemisphere_ext;
