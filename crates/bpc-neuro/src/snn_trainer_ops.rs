use crate::gpu_snn_types::INITIAL_THRESHOLD;
use crate::snn_trainer::{
    ELIGIBILITY_LIMIT, SURROGATE_BETA_MILLI, SnnTrainer, TrainReport, surrogate_fast_sigmoid,
};
use crate::{NeuroError, Result};

struct Cycle {
    margin_milli: Vec<i32>,
    pre_trace: Vec<i32>,
    post_counts: Vec<u32>,
    total_spikes: u32,
}

impl SnnTrainer {
    pub fn train_supervised(
        &mut self,
        drive: &[i32],
        ticks: usize,
        target_steps: &[u32],
    ) -> Result<TrainReport> {
        let n = self.neurons;
        let expected = ticks
            .checked_mul(n)
            .ok_or_else(|| NeuroError::Model("trainer drive size overflow".to_owned()))?;
        if ticks == 0 || target_steps.len() != n || drive.len() != expected {
            return Err(NeuroError::Model(
                "trainer supervised arguments are invalid".to_owned(),
            ));
        }
        let cycle = self.run_cycle(drive, ticks);
        let updates = self.apply_supervised(&cycle, target_steps);
        let total = ticks.saturating_mul(n).max(1);
        let active_ratio_ppm = u32::try_from(
            u64::from(cycle.total_spikes).saturating_mul(1_000_000)
                / u64::try_from(total).unwrap_or(1),
        )
        .unwrap_or(0);
        let divisor = i32::try_from(n).unwrap_or(1);
        let margin_sum = cycle
            .margin_milli
            .iter()
            .fold(0_i32, |acc, value| acc.saturating_add(*value));
        Ok(TrainReport {
            neurons: n,
            ticks,
            total_spikes: cycle.total_spikes,
            active_ratio_ppm,
            avg_margin_milli: margin_sum / divisor,
            updates,
            eligibility_peak: self.eligibility_peak(),
        })
    }

    fn run_cycle(&mut self, drive: &[i32], ticks: usize) -> Cycle {
        let n = self.neurons;
        let threshold_milli = INITIAL_THRESHOLD * 1000;
        let mut membrane = vec![0_i32; n];
        let mut margin_milli = vec![-threshold_milli; n];
        let mut spikes = vec![0_u32; n];
        let mut pre_trace = vec![0_i32; n];
        let mut post_trace = vec![0_i32; n];
        let mut post_counts = vec![0_u32; n];
        let mut total_spikes = 0_u32;
        for tick in 0..ticks {
            let mut next = vec![0_u32; n];
            for post in 0..n {
                let offset = tick.saturating_mul(n).saturating_add(post);
                let mut sum = drive.get(offset).copied().unwrap_or(0).saturating_mul(1000);
                for pre in 0..n {
                    if spikes.get(pre).copied().unwrap_or(0) != 0 {
                        let index = pre.saturating_mul(n).saturating_add(post);
                        let weight = i32::from(self.weights.get(index).copied().unwrap_or(0));
                        sum = sum.saturating_add(weight.saturating_mul(1000));
                    }
                }
                let updated = (membrane.get(post).copied().unwrap_or(0) * 3) / 4 + sum;
                if updated >= threshold_milli {
                    next[post] = 1;
                    if let Some(slot) = post_counts.get_mut(post) {
                        *slot = slot.saturating_add(1);
                    }
                    total_spikes = total_spikes.saturating_add(1);
                    if let Some(slot) = membrane.get_mut(post) {
                        *slot = 0;
                    }
                    margin_milli[post] = 0;
                } else {
                    if let Some(slot) = membrane.get_mut(post) {
                        *slot = updated.clamp(-1_000_000, 1_000_000);
                    }
                    margin_milli[post] =
                        ((updated - threshold_milli).saturating_mul(1000)) / threshold_milli;
                }
            }
            self.accumulate_eligibility(&spikes, &pre_trace, &post_trace, &next);
            for index in 0..n {
                let spike = i32::try_from(next.get(index).copied().unwrap_or(0)).unwrap_or(0);
                pre_trace[index] =
                    (pre_trace[index] * 7 / 8 + spike * 250).min(ELIGIBILITY_LIMIT);
                post_trace[index] =
                    (post_trace[index] * 7 / 8 + spike * 250).min(ELIGIBILITY_LIMIT);
            }
            spikes = next;
        }
        Cycle {
            margin_milli,
            pre_trace,
            post_counts,
            total_spikes,
        }
    }

    fn accumulate_eligibility(
        &mut self,
        spikes: &[u32],
        pre_trace: &[i32],
        post_trace: &[i32],
        next: &[u32],
    ) {
        let n = self.neurons;
        for post in 0..n {
            if next.get(post).copied().unwrap_or(0) != 0 {
                for pre in 0..n {
                    let index = pre.saturating_mul(n).saturating_add(post);
                    if let Some(slot) = self.eligibility.get_mut(index) {
                        *slot = slot
                            .saturating_add(pre_trace.get(pre).copied().unwrap_or(0))
                            .clamp(-ELIGIBILITY_LIMIT, ELIGIBILITY_LIMIT);
                    }
                }
            }
        }
        for pre in 0..n {
            if spikes.get(pre).copied().unwrap_or(0) != 0 {
                for post in 0..n {
                    let index = pre.saturating_mul(n).saturating_add(post);
                    if let Some(slot) = self.eligibility.get_mut(index) {
                        *slot = slot
                            .saturating_sub(post_trace.get(post).copied().unwrap_or(0))
                            .clamp(-ELIGIBILITY_LIMIT, ELIGIBILITY_LIMIT);
                    }
                }
            }
        }
    }

    fn apply_supervised(&mut self, cycle: &Cycle, target_steps: &[u32]) -> usize {
        let n = self.neurons;
        let mut updates = 0_usize;
        for post in 0..n {
            let target =
                i32::try_from(target_steps.get(post).copied().unwrap_or(0)).unwrap_or(0);
            let actual = i32::try_from(cycle.post_counts[post]).unwrap_or(0);
            let error_milli = target.saturating_sub(actual).saturating_mul(1000);
            let phi = surrogate_fast_sigmoid(cycle.margin_milli[post], SURROGATE_BETA_MILLI);
            let grad = error_milli.saturating_mul(phi) / 1000;
            for (pre, &raw_trace) in cycle.pre_trace.iter().enumerate() {
                let index = pre.saturating_mul(n).saturating_add(post);
                let trace = raw_trace.max(1);
                let delta = i64::from(self.supervised_lr_milli)
                    .saturating_mul(i64::from(grad))
                    .saturating_mul(i64::from(trace))
                    / 1_000_000;
                let delta_i32 = i32::try_from(delta).unwrap_or(0);
                if delta_i32 != 0 && self.update_weight(index, delta_i32) {
                    updates = updates.saturating_add(1);
                }
            }
        }
        updates
    }
}
