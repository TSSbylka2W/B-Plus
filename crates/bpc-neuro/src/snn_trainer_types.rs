use crate::gpu_snn_types::INITIAL_THRESHOLD;
use crate::usize_to_u32;

pub const WEIGHT_MIN: i32 = -64;
pub const WEIGHT_MAX: i32 = 64;
pub const ELIGIBILITY_LIMIT: i32 = 1000;
pub const DEFAULT_SUPERVISED_LR_MILLI: i32 = 8;
pub const DEFAULT_REWARD_LR_MILLI: i32 = 32;
pub const DEFAULT_DECAY_MILLI: i32 = 900;
pub const SURROGATE_BETA_MILLI: i32 = 4000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StdpRewardConfig {
    pub count: u32,
    pub reward_milli: i32,
    pub lr_milli: i32,
    pub decay_milli: i32,
    pub min_weight: i32,
    pub max_weight: i32,
}

impl StdpRewardConfig {
    pub fn pack(&self) -> [u8; 32] {
        let mut out = [0_u8; 32];
        let values = [
            self.count,
            u32::from_ne_bytes(self.reward_milli.to_ne_bytes()),
            u32::from_ne_bytes(self.lr_milli.to_ne_bytes()),
            u32::from_ne_bytes(self.decay_milli.to_ne_bytes()),
            u32::from_ne_bytes(self.min_weight.to_ne_bytes()),
            u32::from_ne_bytes(self.max_weight.to_ne_bytes()),
            0,
            0,
        ];
        for (index, value) in values.iter().enumerate() {
            let start = index.saturating_mul(4);
            if let Some(slot) = out.get_mut(start..start.saturating_add(4)) {
                slot.copy_from_slice(&value.to_le_bytes());
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TrainReport {
    pub neurons: usize,
    pub ticks: usize,
    pub total_spikes: u32,
    pub active_ratio_ppm: u32,
    pub avg_margin_milli: i32,
    pub updates: usize,
    pub eligibility_peak: i32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RewardReport {
    pub reward_milli: i32,
    pub updates: usize,
    pub positive: usize,
    pub negative: usize,
    pub eligibility_peak: i32,
}

pub fn surrogate_fast_sigmoid(margin_milli: i32, beta_milli: i32) -> i32 {
    let abs = i64::from(margin_milli.abs());
    let adjusted = 1_000_i64.saturating_add(
        i64::from(beta_milli).saturating_mul(abs) / 1_000,
    );
    let squared = adjusted.saturating_mul(adjusted).max(1);
    let derivative = 1_000_000_000_i64 / squared;
    i32::try_from(derivative.clamp(0, 1_000_000)).unwrap_or(0)
}

fn synapse_hash(index: usize, neurons: usize) -> u32 {
    let mut value = usize_to_u32(index)
        .wrapping_mul(2_654_435_761)
        ^ usize_to_u32(neurons).wrapping_mul(40_503);
    value ^= value >> 16;
    value = value.wrapping_mul(2_147_451_529);
    value ^= value >> 15;
    value = value.wrapping_mul(2_227_739_565);
    value ^ (value >> 16)
}

pub fn sparse_weight(index: usize, neurons: usize) -> i8 {
    let hash = synapse_hash(index, neurons);
    if hash & 7 != 0 {
        return 0;
    }
    let active_fan_in = i32::try_from(neurons / 8).unwrap_or(1).max(1);
    let scale = (INITIAL_THRESHOLD * 2 / active_fan_in).clamp(1, WEIGHT_MAX);
    let spread = 1 + i32::try_from((hash >> 3) % 3).unwrap_or(0);
    let magnitude = (scale * spread / 2).clamp(1, WEIGHT_MAX);
    let signed = if (hash >> 7) & 1 == 0 {
        magnitude
    } else {
        -magnitude
    };
    i8::try_from(signed.clamp(WEIGHT_MIN, WEIGHT_MAX)).unwrap_or(0)
}
