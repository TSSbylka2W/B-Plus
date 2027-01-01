use crate::opt_twist_graph::EDGE_KINDS;
use crate::opt_twist_hemisphere::{
    CHOICE_COUNTS, Decision, KNOB_COUNT, MAX_CHOICES, OptHemisphere,
};
use crate::spike7d::AXES;

const WEIGHT_LIMIT: f32 = 8.0;
const CALLOSUM_LIMIT: f32 = 4.0;
const VALUE_LIMIT: f32 = 4000.0;
const VALUE_AXIS_LIMIT: f32 = 800.0;

fn reward_f32(reward: i64) -> f32 {
    let bounded = reward.clamp(-30_000, 30_000);
    f32::from(i16::try_from(bounded).unwrap_or(0))
}

fn last_choice() -> usize {
    MAX_CHOICES.saturating_sub(1)
}

impl OptHemisphere {
    pub fn reward_update(&mut self, decision: &Decision, reward: i64, lr: f32) {
        self.steps = self.steps.saturating_add(1);
        let advantage = (reward_f32(reward) / 200.0).clamp(-3.0, 3.0);
        if advantage == 0.0 {
            return;
        }
        for k in 0..KNOB_COUNT {
            let count = CHOICE_COUNTS[k].min(MAX_CHOICES);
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
        for row in 0..AXES {
            let mut row_grad = 0.0_f32;
            for k in 0..KNOB_COUNT {
                let count = CHOICE_COUNTS[k].min(MAX_CHOICES);
                let chosen = decision.choices[k];
                for c in 0..count {
                    let target = if chosen == c { 1.0_f32 } else { 0.0_f32 };
                    let coefficient = target - decision.probs[k][c];
                    row_grad = coefficient.mul_add(self.policy[k][c][row], row_grad);
                }
            }
            for col in 0..AXES {
                let delta = lr * 0.5 * advantage * row_grad * (decision.energy[col] - 0.5);
                self.callosum[row][col] =
                    (self.callosum[row][col] + delta).clamp(-CALLOSUM_LIMIT, CALLOSUM_LIMIT);
            }
        }
        for kind in 0..EDGE_KINDS {
            for axis in 0..AXES {
                let delta = lr * 0.2 * advantage * (decision.attn[axis] - 0.5);
                self.edge_attn[kind][axis] =
                    (self.edge_attn[kind][axis] + delta).clamp(-WEIGHT_LIMIT, WEIGHT_LIMIT);
            }
        }
    }

    pub fn dpo_update(
        &mut self,
        winner: &Decision,
        loser: &Decision,
        reward_win: i64,
        reward_lose: i64,
        lr: f32,
    ) {
        let margin = reward_f32(reward_win.saturating_sub(reward_lose));
        if margin <= 0.0 {
            return;
        }
        let scaled = (margin / 150.0).min(4.0);
        let pref = 1.0 / (1.0 + (-scaled).exp());
        let factor = lr * (1.0 - pref) * scaled;
        if factor <= 0.0 {
            return;
        }
        self.steps = self.steps.saturating_add(1);
        for k in 0..KNOB_COUNT {
            let cw = winner.choices[k].min(last_choice());
            let cl = loser.choices[k].min(last_choice());
            if cw == cl {
                continue;
            }
            let gain_w = factor * (1.0 - winner.probs[k][cw]);
            let drop_l = factor * loser.probs[k][cl];
            for a in 0..AXES {
                let up = gain_w * (winner.callosum[a] - 0.5);
                let down = drop_l * (loser.callosum[a] - 0.5);
                self.policy[k][cw][a] =
                    (self.policy[k][cw][a] + up).clamp(-WEIGHT_LIMIT, WEIGHT_LIMIT);
                self.policy[k][cl][a] =
                    (self.policy[k][cl][a] - down).clamp(-WEIGHT_LIMIT, WEIGHT_LIMIT);
            }
            self.bias[k][cw] = gain_w
                .mul_add(0.5, self.bias[k][cw])
                .clamp(-WEIGHT_LIMIT, WEIGHT_LIMIT);
            self.bias[k][cl] = drop_l
                .mul_add(-0.5, self.bias[k][cl])
                .clamp(-WEIGHT_LIMIT, WEIGHT_LIMIT);
        }
    }

    pub fn update_value(&mut self, decision: &Decision, reward: i64, lr: f32) {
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
        for k in 0..KNOB_COUNT {
            let c = decision.choices[k].min(last_choice());
            self.value_choice[k][c] = step
                .mul_add(0.2, self.value_choice[k][c])
                .clamp(-VALUE_LIMIT, VALUE_LIMIT);
        }
    }
}
