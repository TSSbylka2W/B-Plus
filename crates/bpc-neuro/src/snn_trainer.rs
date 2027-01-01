use crate::snn_trainer_types::sparse_weight;
pub use crate::snn_trainer_types::{
    DEFAULT_DECAY_MILLI, DEFAULT_REWARD_LR_MILLI, DEFAULT_SUPERVISED_LR_MILLI, ELIGIBILITY_LIMIT,
    RewardReport, SURROGATE_BETA_MILLI, StdpRewardConfig, TrainReport, WEIGHT_MAX, WEIGHT_MIN,
    surrogate_fast_sigmoid,
};
use crate::{NeuroError, Result, usize_to_u32};

pub struct SnnTrainer {
    pub neurons: usize,
    pub(crate) weights: Vec<i8>,
    pub(crate) eligibility: Vec<i32>,
    pub supervised_lr_milli: i32,
    pub reward_lr_milli: i32,
    pub decay_milli: i32,
}

impl SnnTrainer {
    pub fn new(neurons: usize) -> Result<Self> {
        if neurons == 0 {
            return Err(NeuroError::Model(
                "trainer neurons must be positive".to_owned(),
            ));
        }
        let count = neurons
            .checked_mul(neurons)
            .ok_or_else(|| NeuroError::Model("trainer weight size overflow".to_owned()))?;
        let weights = (0..count)
            .map(|index| sparse_weight(index, neurons))
            .collect();
        Ok(Self {
            neurons,
            weights,
            eligibility: vec![0; count],
            supervised_lr_milli: DEFAULT_SUPERVISED_LR_MILLI,
            reward_lr_milli: DEFAULT_REWARD_LR_MILLI,
            decay_milli: DEFAULT_DECAY_MILLI,
        })
    }

    pub fn from_weights(neurons: usize, weights: Vec<i8>) -> Result<Self> {
        let mut trainer = Self::new(neurons)?;
        if weights.len() != trainer.weights.len() {
            return Err(NeuroError::Model(
                "trainer weights length mismatch".to_owned(),
            ));
        }
        trainer.weights = weights;
        Ok(trainer)
    }

    pub fn weights(&self) -> &[i8] {
        &self.weights
    }

    pub fn eligibility(&self) -> &[i32] {
        &self.eligibility
    }

    pub fn nonzero_weights(&self) -> usize {
        self.weights.iter().filter(|value| **value != 0).count()
    }

    pub fn reward_config(&self, reward_milli: i32) -> StdpRewardConfig {
        StdpRewardConfig {
            count: usize_to_u32(self.weights.len()),
            reward_milli,
            lr_milli: self.reward_lr_milli,
            decay_milli: self.decay_milli,
            min_weight: WEIGHT_MIN,
            max_weight: WEIGHT_MAX,
        }
    }

    pub fn apply_compiler_reward(&mut self, reward_milli: i32) -> RewardReport {
        let config = self.reward_config(reward_milli);
        let mut report = RewardReport {
            reward_milli,
            ..RewardReport::default()
        };
        for index in 0..self.weights.len() {
            let e = self.eligibility.get(index).copied().unwrap_or(0);
            let modulated = e.saturating_mul(config.reward_milli) / 1000;
            let delta = modulated.saturating_mul(config.lr_milli) / 1000;
            if delta != 0 && self.update_weight(index, delta) {
                report.updates = report.updates.saturating_add(1);
                if delta > 0 {
                    report.positive = report.positive.saturating_add(1);
                } else {
                    report.negative = report.negative.saturating_add(1);
                }
            }
            if let Some(slot) = self.eligibility.get_mut(index) {
                *slot = e.saturating_mul(config.decay_milli) / 1000;
            }
        }
        report.eligibility_peak = self.eligibility_peak();
        report
    }

    pub fn apply_token_rewards(
        &mut self,
        context_tokens: &[u32],
        chosen_tokens: &[u32],
        rewards_milli: &[i32],
    ) -> RewardReport {
        let n = self.neurons;
        if n == 0 || chosen_tokens.is_empty() {
            return RewardReport::default();
        }
        let mut report = RewardReport::default();
        let mut reward_sum = 0_i32;
        for (position, &token) in chosen_tokens.iter().enumerate() {
            let reward = rewards_milli.get(position).copied().unwrap_or(0);
            reward_sum = reward_sum.saturating_add(reward);
            if reward == 0 {
                continue;
            }
            let magnitude = (reward.abs() / 100).clamp(1, 8);
            let delta = if reward > 0 { magnitude } else { -magnitude };
            let post = crate::u32_to_usize(token) % n;
            let context = context_tokens
                .get(
                    context_tokens
                        .len()
                        .saturating_sub(1)
                        .saturating_sub(position % 4),
                )
                .copied()
                .unwrap_or(token);
            let pre = (crate::u32_to_usize(context).wrapping_add(position)) % n;
            let index = pre.saturating_mul(n).saturating_add(post);
            if let Some(slot) = self.eligibility.get_mut(index) {
                *slot = slot
                    .saturating_add(reward)
                    .clamp(-ELIGIBILITY_LIMIT, ELIGIBILITY_LIMIT);
                report.eligibility_peak = report.eligibility_peak.max(slot.abs());
            }
            if self.update_weight(index, delta) {
                report.updates = report.updates.saturating_add(1);
                if delta > 0 {
                    report.positive = report.positive.saturating_add(1);
                } else {
                    report.negative = report.negative.saturating_add(1);
                }
            }
        }
        report.reward_milli = reward_sum;
        report.eligibility_peak = report.eligibility_peak.max(self.eligibility_peak());
        report
    }

    pub(crate) fn update_weight(&mut self, index: usize, delta: i32) -> bool {
        let Some(slot) = self.weights.get_mut(index) else {
            return false;
        };
        let updated = i32::from(*slot)
            .saturating_add(delta)
            .clamp(WEIGHT_MIN, WEIGHT_MAX);
        let coerced = i8::try_from(updated).unwrap_or(0);
        let changed = coerced != *slot;
        *slot = coerced;
        changed
    }

    pub fn eligibility_peak(&self) -> i32 {
        self.eligibility
            .iter()
            .map(|value| value.abs())
            .max()
            .unwrap_or(0)
    }
}

#[path = "snn_trainer_ops.rs"]
mod ops;

#[cfg(test)]
#[path = "snn_trainer_tests.rs"]
mod tests;
