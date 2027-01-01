use crate::opt_twist::OptTwistReport;
use crate::opt_twist_actions::OPT_TWIST_SAMPLES;
use crate::opt_twist_eval::{evaluate, lower_failure, lower_unoptimized};
use crate::opt_twist_features::extract;
use crate::opt_twist_hemisphere::{Lcg, OptHemisphere};
use crate::opt_twist_log::{account, append_log};
use crate::opt_twist_native::NativeCache;
use crate::opt_twist_policy::{OptTwistAction, default_action, sampled_action, temperature};
use std::path::Path;

pub const SAMPLED_PER_SAMPLE: usize = 4;
const POLICY_LR: f32 = 0.06;
const VALUE_LR: f32 = 0.02;
const DPO_LR: f32 = 0.05;
const DPO_MARGIN: i64 = 50;

fn cycle_seed(cycle: usize, sample: &str) -> u64 {
    let mut hash = 0x9e37_79b9_7f4a_7c15_u64
        ^ u64::try_from(cycle)
            .unwrap_or(0)
            .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    for byte in sample.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn build_actions(
    hemisphere: &OptHemisphere,
    features: &[f32],
    cycle: usize,
    sample: &str,
) -> Vec<OptTwistAction> {
    let mut actions = Vec::with_capacity(SAMPLED_PER_SAMPLE.saturating_add(1));
    actions.push(default_action(hemisphere, features));
    let mut rng = Lcg::new(cycle_seed(cycle, sample));
    let heat = temperature(cycle);
    for index in 0..SAMPLED_PER_SAMPLE {
        let prefix = format!("policy_{cycle}_{index}");
        actions.push(sampled_action(hemisphere, features, heat, &mut rng, &prefix));
    }
    actions
}

struct Pair {
    best: Option<(usize, i64)>,
    worst: Option<(usize, i64)>,
}

fn learn_sample(
    hemisphere: &mut OptHemisphere,
    actions: &[OptTwistAction],
    results: &[crate::opt_twist::OptTwistRun],
    report: &mut OptTwistReport,
) {
    let mut pair = Pair {
        best: None,
        worst: None,
    };
    for (index, result) in results.iter().enumerate() {
        if result.status != "ok" {
            continue;
        }
        let Some(action) = actions.get(index) else {
            continue;
        };
        hemisphere.update_value(&action.decision, result.reward, VALUE_LR);
        if !action.sampled {
            continue;
        }
        hemisphere.reward_update(&action.decision, result.reward, POLICY_LR);
        report.learn_updates = report.learn_updates.saturating_add(1);
        if pair.best.is_none_or(|(_, reward)| result.reward > reward) {
            pair.best = Some((index, result.reward));
        }
        if pair.worst.is_none_or(|(_, reward)| result.reward < reward) {
            pair.worst = Some((index, result.reward));
        }
    }
    if let (Some((best_index, best_reward)), Some((worst_index, worst_reward))) =
        (pair.best, pair.worst)
    {
        let margin = best_reward.saturating_sub(worst_reward);
        if best_index != worst_index
            && margin >= DPO_MARGIN
            && let (Some(winner), Some(loser)) =
                (actions.get(best_index), actions.get(worst_index))
        {
            hemisphere.dpo_update(
                &winner.decision,
                &loser.decision,
                best_reward,
                worst_reward,
                DPO_LR,
            );
            report.dpo_pairs = report.dpo_pairs.saturating_add(1);
        }
    }
}

pub fn run_cycle(
    cycle: usize,
    hemisphere: &mut OptHemisphere,
    cache: &mut NativeCache,
    report: &mut OptTwistReport,
    log_path: &Path,
) {
    for (sample, source) in OPT_TWIST_SAMPLES {
        let file = format!("neuro_opt_twist_{sample}.bplus");
        let original = match lower_unoptimized(source, &file) {
            Ok(program) => program,
            Err(detail) => {
                let entry = lower_failure(cycle, sample, &detail);
                append_log(log_path, &entry);
                account(report, entry);
                continue;
            }
        };
        let features = extract(&original);
        let actions = build_actions(hemisphere, &features, cycle, sample);
        let mut results = Vec::with_capacity(actions.len());
        for action in &actions {
            let result = evaluate(cycle, sample, &original, action, cache, hemisphere);
            append_log(log_path, &result);
            results.push(result);
        }
        learn_sample(hemisphere, &actions, &results, report);
        for result in results {
            account(report, result);
        }
    }
}
