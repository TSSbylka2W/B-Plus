use super::{SampleOutcome, TwistRuntime, SAMPLED_PER_SAMPLE, cycle_seed};
use crate::opt_twist::OptTwistRun;
use crate::opt_twist_eval::{
    evaluate_duel, lower_failure, lower_unoptimized, reference_failure,
};
use crate::opt_twist_graph::GraphFeatures;
use crate::opt_twist_hemisphere::{KNOB_COUNT, Lcg, OptHemisphere};
use crate::opt_twist_log::{account, append_log};
use crate::opt_twist_policy::{
    OptTwistAction, bucket_temperature, cached_action, default_action, sampled_action,
};
use crate::opt_twist_synth::SynthTask;

pub(super) fn build_actions(
    hemisphere: &OptHemisphere,
    graph: &GraphFeatures,
    cycle: usize,
    sample: &str,
    cached: Option<[usize; KNOB_COUNT]>,
    confident: bool,
) -> Vec<OptTwistAction> {
    let mut actions = Vec::with_capacity(SAMPLED_PER_SAMPLE.saturating_add(1));
    match cached {
        Some(choices) => actions.push(cached_action(hemisphere, graph, &choices)),
        None => actions.push(default_action(hemisphere, graph)),
    }
    if confident {
        return actions;
    }
    let mut rng = Lcg::new(cycle_seed(cycle, sample));
    let heat = bucket_temperature(hemisphere, graph, cycle);
    for index in 0..SAMPLED_PER_SAMPLE {
        let prefix = format!("policy_{cycle}_{index}");
        actions.push(sampled_action(
            hemisphere, graph, heat, &mut rng, &prefix,
        ));
    }
    actions
}

pub(super) fn summarize(results: &[OptTwistRun]) -> Option<SampleOutcome> {
    let mut best: Option<i64> = None;
    let mut anchor: Option<i64> = None;
    for (index, result) in results.iter().enumerate() {
        if result.status != "ok" {
            continue;
        }
        best = Some(best.map_or(result.reward, |value| value.max(result.reward)));
        if index == 0 {
            anchor = Some(result.reward);
        }
    }
    let best_reward = best?;
    let anchor_reward = anchor.unwrap_or(best_reward);
    Some(SampleOutcome {
        best_reward,
        anchor_reward,
        best_choices: None,
    })
}

pub(super) fn duel_results(
    runtime: &mut TwistRuntime<'_>,
    cycle: usize,
    sample: &str,
    task: &SynthTask,
    actions: &[OptTwistAction],
) -> Option<Vec<OptTwistRun>> {
    let duel_file = format!("neuro_opt_twist_{sample}_duel.bplus");
    let original = match lower_unoptimized(&task.duel_source, &duel_file) {
        Ok(program) => program,
        Err(detail) => {
            let entry = lower_failure(cycle, sample, &detail);
            append_log(runtime.log_path, &entry);
            account(runtime.report, entry);
            return None;
        }
    };
    let reference = match runtime.llvm.measure_rust(&task.rust_source, sample) {
        Ok(value) => value,
        Err(detail) => {
            let entry = reference_failure(cycle, sample, &detail);
            append_log(runtime.log_path, &entry);
            account(runtime.report, entry);
            return None;
        }
    };
    let mut results = Vec::with_capacity(actions.len());
    for action in actions {
        let result = evaluate_duel(
            cycle,
            sample,
            &original,
            action,
            &mut *runtime.llvm,
            reference.0,
            &reference.1,
        );
        append_log(runtime.log_path, &result);
        results.push(result);
    }
    Some(results)
}
