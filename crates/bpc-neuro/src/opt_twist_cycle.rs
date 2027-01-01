use crate::opt_twist::OptTwistReport;
use crate::opt_twist_actions::OPT_TWIST_SAMPLES;
use crate::opt_twist_cache::{PolicyCache, feature_hash};
use crate::opt_twist_curriculum::Curriculum;
use crate::opt_twist_eval::{evaluate, lower_failure, lower_unoptimized};
use crate::opt_twist_graph::extract_graph;
use crate::opt_twist::harvest::HarvestEntry;
use crate::opt_twist_hemisphere::{KNOB_COUNT, Lcg, OptHemisphere, graph_bucket};
use crate::opt_twist_llvm::LlvmOracle;
use crate::opt_twist_log::{account, append_log};
use crate::opt_twist_native::NativeCache;
use crate::opt_twist_policy::{OptTwistAction, bucket_confident};
use crate::opt_twist_replay::ReplayBuffer;
use crate::opt_twist_synth::{SynthTask, build_task};
use std::path::Path;

mod cycle_ext;
use cycle_ext::{build_actions, duel_results, summarize};

pub const SAMPLED_PER_SAMPLE: usize = 4;
pub const DUEL_PERIOD: usize = 10;
const POLICY_LR: f32 = 0.06;
const VALUE_LR: f32 = 0.02;
const DPO_LR: f32 = 0.05;
const DPO_MARGIN: i64 = 50;

pub struct TwistRuntime<'a> {
    pub cycle: usize,
    pub hemisphere: &'a mut OptHemisphere,
    pub native: &'a mut NativeCache,
    pub policy: &'a mut PolicyCache,
    pub replay: &'a mut ReplayBuffer,
    pub curriculum: &'a mut Curriculum,
    pub llvm: &'a mut LlvmOracle,
    pub report: &'a mut OptTwistReport,
    pub log_path: &'a Path,
    pub gpu: Option<&'a mut crate::gpu_opt_hemisphere::GpuOptHemisphere>,
}

pub(super) struct SampleOutcome {
    pub(super) best_reward: i64,
    pub(super) anchor_reward: i64,
    pub(super) best_choices: Option<[usize; KNOB_COUNT]>,
}

pub(super) fn cycle_seed(cycle: usize, sample: &str) -> u64 {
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

struct Pair {
    best: Option<(usize, i64)>,
    worst: Option<(usize, i64)>,
}

fn learn_sample(
    runtime: &mut TwistRuntime<'_>,
    actions: &[OptTwistAction],
    results: &[crate::opt_twist::OptTwistRun],
    key: u64,
    bucket: usize,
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
        runtime
            .hemisphere
            .update_value(&action.decision, result.reward, VALUE_LR);
        runtime
            .hemisphere
            .note_bucket_error(bucket, &action.decision, result.reward);
        runtime.policy.record(key, action.decision.choices, result.reward);
        if !action.sampled {
            continue;
        }
        runtime
            .hemisphere
            .reward_update(&action.decision, result.reward, POLICY_LR);
        runtime.report.learn_updates = runtime.report.learn_updates.saturating_add(1);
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
            runtime.hemisphere.dpo_update(
                &winner.decision,
                &loser.decision,
                best_reward,
                worst_reward,
                DPO_LR,
            );
            runtime.report.dpo_pairs = runtime.report.dpo_pairs.saturating_add(1);
            if runtime.replay.record(
                &winner.decision,
                &loser.decision,
                best_reward,
                worst_reward,
            ) {
                runtime.report.replay_stores = runtime.report.replay_stores.saturating_add(1);
            }
        }
    }
}

fn run_sample(
    runtime: &mut TwistRuntime<'_>,
    sample: &str,
    source: &str,
    duel: Option<&SynthTask>,
) -> Option<SampleOutcome> {
    let cycle = runtime.cycle;
    let file = format!("neuro_opt_twist_{sample}.bplus");
    let original = match lower_unoptimized(source, &file) {
        Ok(program) => program,
        Err(detail) => {
            let entry = lower_failure(cycle, sample, &detail);
            append_log(runtime.log_path, &entry);
            account(runtime.report, entry);
            return None;
        }
    };
    let graph = extract_graph(&original);
    let key = feature_hash(&graph.signature());
    let bucket = graph_bucket(&graph.global);
    let entry = runtime.policy.lookup(key);
    if entry.is_some() {
        runtime.report.policy_hits = runtime.report.policy_hits.saturating_add(1);
    }
    let confident =
        duel.is_none() && entry.is_some() && bucket_confident(runtime.hemisphere, &graph);
    let choices = entry.map(|value| value.choices);
    let actions = build_actions(
        &*runtime.hemisphere,
        &graph,
        cycle,
        sample,
        choices,
        confident,
    );
    let results = match duel {
        Some(task) => duel_results(runtime, cycle, sample, task, &actions)?,
        None => {
            let mut out = Vec::with_capacity(actions.len());
            for action in &actions {
                let result = evaluate(
                    cycle,
                    sample,
                    &original,
                    action,
                    &mut *runtime.native,
                    &*runtime.hemisphere,
                    bucket,
                );
                append_log(runtime.log_path, &result);
                out.push(result);
            }
            out
        }
    };
    let mut outcome = summarize(&results)?;
    outcome.best_choices = results
        .iter()
        .enumerate()
        .filter(|(_, result)| result.status == "ok")
        .max_by_key(|(_, result)| result.reward)
        .and_then(|(index, _)| actions.get(index))
        .map(|action| action.decision.choices);
    learn_sample(runtime, &actions, &results, key, bucket);
    for result in results {
        account(runtime.report, result);
    }
    Some(outcome)
}

pub(crate) fn run_harvest_duel(
    runtime: &mut TwistRuntime<'_>,
    entry: &HarvestEntry,
) -> Option<i64> {
    let name = format!("harvest_{}", entry.name);
    let task = build_task(&name, entry.archetype, entry.difficulty, entry.seed);
    runtime.report.harvest_runs = runtime.report.harvest_runs.saturating_add(1);
    let outcome = run_sample(runtime, &task.name, &task.source, Some(&task))?;
    let reward = outcome.best_reward;
    runtime.report.duel_runs = runtime.report.duel_runs.saturating_add(1);
    if reward > 0 {
        runtime.report.duel_wins = runtime.report.duel_wins.saturating_add(1);
        runtime.report.harvest_wins = runtime.report.harvest_wins.saturating_add(1);
        if let Some(choices) = outcome.best_choices {
            runtime.policy.record(entry.key, choices, reward);
        }
    } else {
        runtime.report.duel_losses = runtime.report.duel_losses.saturating_add(1);
    }
    runtime.curriculum.observe(
        task.archetype,
        reward,
        outcome.anchor_reward,
        reward <= 0,
    );
    runtime.report.curriculum_updates = runtime.report.curriculum_updates.saturating_add(1);
    Some(reward)
}

pub fn run_duel_task(runtime: &mut TwistRuntime<'_>, task: &SynthTask) -> Option<i64> {
    runtime.report.synthetic_runs = runtime.report.synthetic_runs.saturating_add(1);
    let outcome = run_sample(runtime, &task.name, &task.source, Some(task))?;
    let reward = outcome.best_reward;
    runtime.report.duel_runs = runtime.report.duel_runs.saturating_add(1);
    if reward > 0 {
        runtime.report.duel_wins = runtime.report.duel_wins.saturating_add(1);
    } else {
        runtime.report.duel_losses = runtime.report.duel_losses.saturating_add(1);
    }
    runtime.curriculum.observe(
        task.archetype,
        reward,
        outcome.anchor_reward,
        reward <= 0,
    );
    runtime.report.curriculum_updates = runtime.report.curriculum_updates.saturating_add(1);
    Some(reward)
}

pub fn run_cycle(runtime: &mut TwistRuntime<'_>) {
    if runtime.gpu.is_some() {
        crate::gpu_opt_train::run_gpu_cycle(runtime);
        return;
    }
    let cycle = runtime.cycle;
    for (sample, source) in OPT_TWIST_SAMPLES {
        run_sample(runtime, sample, source, None);
    }
    let duel_active = (cycle + 1) % DUEL_PERIOD == 0;
    let (archetype, difficulty, bits) = runtime.curriculum.choose(cycle);
    let name = format!("synth_{cycle}");
    let task = build_task(&name, archetype, difficulty, bits);
    runtime.report.synthetic_runs = runtime.report.synthetic_runs.saturating_add(1);
    let duel = if duel_active { Some(&task) } else { None };
    if let Some(outcome) = run_sample(runtime, &task.name, &task.source, duel) {
        let duel_lost = duel_active && outcome.best_reward <= 0;
        if duel_active {
            runtime.report.duel_runs = runtime.report.duel_runs.saturating_add(1);
            if outcome.best_reward > 0 {
                runtime.report.duel_wins = runtime.report.duel_wins.saturating_add(1);
            } else {
                runtime.report.duel_losses = runtime.report.duel_losses.saturating_add(1);
            }
        }
        runtime.curriculum.observe(
            task.archetype,
            outcome.best_reward,
            outcome.anchor_reward,
            duel_lost,
        );
        runtime.report.curriculum_updates = runtime.report.curriculum_updates.saturating_add(1);
    }
    let mut rng = Lcg::new(cycle_seed(cycle, "replay"));
    let applied = runtime.replay.distill(&mut *runtime.hemisphere, &mut rng);
    runtime.report.replay_updates = runtime.report.replay_updates.saturating_add(applied);
}
