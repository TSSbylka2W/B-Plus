use crate::dual::{Dual, lif_threshold_margin};
use crate::polyhedral::SpikeDomain;
use crate::snn_core::{LayerTrace, SnnCore, SnnLayer, SpikeTrace, WEIGHT_LIMIT};

pub const MAX_PAIRS_PER_LAYER: usize = 4096;
pub const REWARD_STEP: i16 = 1;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StdpStats {
    pub updates: u64,
    pub reinforced: u64,
    pub suppressed: u64,
    pub reward_sum: i64,
    pub reward_derivative: i64,
}

#[derive(Clone, Debug)]
pub struct StdpTrainer {
    pub limit: i16,
    pub stats: StdpStats,
}

impl Default for StdpTrainer {
    fn default() -> Self {
        Self::new()
    }
}

pub fn error_penalty(code: &str) -> i16 {
    let bytes = code.as_bytes();
    if bytes.len() != 5 || bytes[0] != b'E' {
        return 0;
    }
    match code {
        "E0521" | "E0522" => 3,
        "E0584" => 4,
        _ => 2,
    }
}

pub fn feedback_delta(success: bool, error_code: Option<&str>) -> i16 {
    if success {
        return REWARD_STEP;
    }
    error_code.map_or(-REWARD_STEP, |item| {
        let penalty = error_penalty(item);
        if penalty > 0 { -penalty } else { -REWARD_STEP }
    })
}

pub fn trace_margin_dual(layer: &SnnLayer, trace: &LayerTrace, post: usize, delta: i16) -> Dual {
    let domain = SpikeDomain {
        inputs: layer.inputs,
        outputs: layer.outputs,
    };
    if !domain.contains_post(post) {
        return Dual::new(-i64::from(layer.threshold), 0);
    }
    let mut potential = Dual::constant(0);
    for &pre in &trace.pre {
        if let Some(index) = domain.index(pre, post)
            && let Some(weight) = layer.weights.get(index)
        {
            potential = potential.plus(Dual::new(i64::from(weight), i64::from(delta)));
        }
    }
    let threshold = Dual::constant(i64::from(layer.threshold));
    lif_threshold_margin(potential, threshold)
}

impl StdpTrainer {
    pub fn new() -> Self {
        Self {
            limit: WEIGHT_LIMIT,
            stats: StdpStats::default(),
        }
    }

    pub fn apply_trace(&mut self, core: &mut SnnCore, trace: &SpikeTrace, delta: i16) -> i64 {
        let report = crate::parallel_stdp::parallel_apply_trace(core, trace, delta, self.limit);
        let updates = report.updates;
        self.stats.updates = self.stats.updates.saturating_add(updates);
        self.stats.reward_derivative = self
            .stats
            .reward_derivative
            .saturating_add(report.dual_slope);
        if delta >= 0 {
            self.stats.reinforced = self.stats.reinforced.saturating_add(updates);
        } else {
            self.stats.suppressed = self.stats.suppressed.saturating_add(updates);
        }
        let reward = i64::from(delta).saturating_mul(i64::try_from(updates).unwrap_or(i64::MAX));
        self.stats.reward_sum = self.stats.reward_sum.saturating_add(reward);
        reward
    }

    pub fn apply_compiler_feedback(
        &mut self,
        core: &mut SnnCore,
        trace: &SpikeTrace,
        success: bool,
        error_code: Option<&str>,
    ) -> i16 {
        let delta = feedback_delta(success, error_code);
        let _ = self.apply_trace(core, trace, delta);
        delta
    }

    pub fn margin_reward_derivative(
        &self,
        core: &SnnCore,
        trace: &SpikeTrace,
        target: usize,
        predicted: usize,
        delta: i16,
    ) -> i64 {
        let (Some(layer), Some(last_trace)) = (core.layers.last(), trace.layers.last()) else {
            return 0;
        };
        let target_margin = trace_margin_dual(layer, last_trace, target, delta);
        let predicted_margin = trace_margin_dual(layer, last_trace, predicted, -delta);
        target_margin.slope.saturating_sub(predicted_margin.slope)
    }

    pub fn reinforce_target(
        &mut self,
        core: &mut SnnCore,
        trace: &SpikeTrace,
        target: usize,
        predicted: usize,
        delta: i16,
    ) -> u64 {
        let Some(last_layer) = core.layers.last_mut() else {
            return 0;
        };
        let Some(last_trace) = trace.layers.last() else {
            return 0;
        };
        let report = crate::parallel_stdp::parallel_reinforce_target(
            last_layer, last_trace, target, predicted, delta, self.limit,
        );
        let updates = report.updates;
        let gradient = report.dual_slope;
        self.stats.reward_derivative = self.stats.reward_derivative.saturating_add(gradient);
        self.stats.updates = self.stats.updates.saturating_add(updates);
        if delta >= 0 {
            self.stats.reinforced = self.stats.reinforced.saturating_add(updates);
        } else {
            self.stats.suppressed = self.stats.suppressed.saturating_add(updates);
        }
        let reward = i64::from(delta).saturating_mul(i64::try_from(updates).unwrap_or(i64::MAX));
        self.stats.reward_sum = self.stats.reward_sum.saturating_add(reward);
        updates
    }

    pub fn suppress_errors(
        &mut self,
        core: &mut SnnCore,
        trace: &SpikeTrace,
        error_code: &str,
    ) -> i16 {
        let delta = -error_penalty(error_code).max(REWARD_STEP);
        let _ = self.apply_trace(core, trace, delta);
        delta
    }
}

#[cfg(test)]
mod tests {
    use super::{StdpTrainer, error_penalty, feedback_delta};
    use crate::snn_core::{LayerTrace, SpikeTrace};

    fn trace_for(pre: &[usize], post: &[usize]) -> SpikeTrace {
        SpikeTrace {
            layers: vec![LayerTrace {
                pre: pre.to_vec(),
                post: post.to_vec(),
            }],
        }
    }

    #[test]
    fn hebbian_update_clamps_and_tracks_stats() {
        let mut core = crate::snn_core::SnnCore::with_sizes(&[4, 4]);
        let trace = trace_for(&[1, 2], &[3]);
        let before = core.layers[0].weights[7];
        let mut trainer = StdpTrainer::new();
        let reward = trainer.apply_trace(&mut core, &trace, 2);
        assert_eq!(core.layers[0].weights[7], before + 2);
        assert!(reward > 0);
        assert_eq!(trainer.stats.reinforced, 2);
        let target_before = core.layers[0].weights[9];
        let updates = trainer.reinforce_target(&mut core, &trace, 1, 0, 1);
        assert_eq!(updates, 4);
        assert_eq!(core.layers[0].weights[9], target_before + 1);
    }

    #[test]
    fn compiler_feedback_rewards_success_and_suppresses_errors() {
        let mut core = crate::snn_core::SnnCore::with_sizes(&[4, 4]);
        let trace = trace_for(&[0], &[1]);
        let mut trainer = StdpTrainer::new();
        let before = core.layers[0].weights[1];
        let delta = trainer.apply_compiler_feedback(&mut core, &trace, false, Some("E0521"));
        let after = core.layers[0].weights[1];
        assert_eq!(delta, -3);
        assert!(after < before);
        let delta_ok = trainer.apply_compiler_feedback(&mut core, &trace, true, None);
        assert_eq!(delta_ok, 1);
        assert!(core.layers[0].weights[1] > after);
    }

    #[test]
    fn dual_threshold_margin_tracks_exact_reward_slope() {
        let mut core = crate::snn_core::SnnCore::with_sizes(&[4, 4]);
        let trace = trace_for(&[1, 2], &[3]);
        let layer = &core.layers[0];
        let expected =
            i64::from(layer.weights[7]) + i64::from(layer.weights[11]) - i64::from(layer.threshold);
        let margin = super::trace_margin_dual(layer, &trace.layers[0], 3, 2);
        assert_eq!(margin.value, expected);
        assert_eq!(margin.slope, 4);
        let mut trainer = StdpTrainer::new();
        assert_eq!(trainer.margin_reward_derivative(&core, &trace, 3, 0, 2), 8);
        let updates = trainer.reinforce_target(&mut core, &trace, 3, 0, 2);
        assert!(updates > 0);
        assert_eq!(trainer.stats.reward_derivative, 8);
    }

    #[test]
    fn error_penalties_cover_key_e_codes() {
        assert_eq!(error_penalty("E0521"), 3);
        assert_eq!(error_penalty("E0522"), 3);
        assert_eq!(error_penalty("E0584"), 4);
        assert_eq!(error_penalty("E0302"), 2);
        assert_eq!(error_penalty("not-an-error"), 0);
        assert_eq!(feedback_delta(false, Some("E0584")), -4);
        assert_eq!(feedback_delta(false, None), -1);
    }
}
