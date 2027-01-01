use super::{
    GPU_CHOICE_COUNTS, GPU_FLAT_LEN, GPU_KNOB_COUNT, GPU_MAX_CHOICES, GpuDecision,
    GpuOptHemisphere,
};
use crate::spike7d::AXES;

const WEIGHT_LIMIT: f32 = 8.0;
const VALUE_LIMIT: f32 = 4000.0;
const VALUE_AXIS_LIMIT: f32 = 800.0;

fn reward_f32(reward: i64) -> f32 {
    f32::from(i16::try_from(reward.clamp(-30_000, 30_000)).unwrap_or(0))
}

impl GpuOptHemisphere {
    pub fn reward_update(&mut self, decision: &GpuDecision, reward: i64, lr: f32) {
        self.steps = self.steps.saturating_add(1);
        let advantage = (reward_f32(reward) / 200.0).clamp(-3.0, 3.0);
        if advantage == 0.0 {
            return;
        }
        for k in 0..GPU_KNOB_COUNT {
            let count = GPU_CHOICE_COUNTS[k].min(GPU_MAX_CHOICES);
            let chosen = decision.choices[k];
            for c in 0..count {
                let target = if chosen == c { 1.0_f32 } else { 0.0_f32 };
                let delta = lr * advantage * (target - decision.probs[k][c]);
                for a in 0..AXES {
                    let input = decision.callosum[a] - 0.5;
                    self.policy[k][c][a] = delta
                        .mul_add(input, self.policy[k][c][a])
                        .clamp(-WEIGHT_LIMIT, WEIGHT_LIMIT);
                }
                self.bias[k][c] = (self.bias[k][c] + delta).clamp(-WEIGHT_LIMIT, WEIGHT_LIMIT);
            }
        }
    }

    pub fn update_value(&mut self, decision: &GpuDecision, reward: i64, lr: f32) {
        let actual = reward_f32(reward);
        let error = actual - self.value(decision);
        let step = (lr * error).clamp(-80.0, 80.0);
        self.value_bias = (self.value_bias + step).clamp(-VALUE_LIMIT, VALUE_LIMIT);
        for axis in 0..AXES {
            let delta = step * decision.callosum[axis];
            self.value_axes[axis] = delta
                .mul_add(0.3, self.value_axes[axis])
                .clamp(-VALUE_AXIS_LIMIT, VALUE_AXIS_LIMIT);
        }
        for k in 0..GPU_KNOB_COUNT {
            let c = decision.choices[k].min(GPU_MAX_CHOICES.saturating_sub(1));
            self.value_choice[k][c] = step
                .mul_add(0.2, self.value_choice[k][c])
                .clamp(-VALUE_LIMIT, VALUE_LIMIT);
        }
    }

    pub fn flatten(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(GPU_FLAT_LEN);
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
        out
    }

    pub fn restore(&mut self, data: &[f32]) -> bool {
        if data.len() != GPU_FLAT_LEN {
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
        true
    }
}
