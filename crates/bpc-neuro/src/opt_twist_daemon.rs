use crate::gpu_opt_train::TrainTarget;
use crate::opt_twist::OptTwistReport;
use crate::opt_twist::harvest::{HarvestEntry, HarvestQueue, auto_inject_assets};
use crate::opt_twist_cache::PolicyCache;
use crate::opt_twist_curriculum::Curriculum;
use crate::opt_twist_cycle::{TwistRuntime, run_cycle, run_duel_task, run_harvest_duel};
use crate::opt_twist_hard_cases::HardCases;
use crate::opt_twist_hemisphere::Lcg;
use crate::opt_twist_llvm::LlvmOracle;
use crate::opt_twist_log::log_path_for;
use crate::opt_twist_native::NativeCache;
use crate::opt_twist_replay::ReplayBuffer;
use crate::opt_twist_synth::{SynthTask, build_task};
use crate::opt_twist_weights::{load_or_seed, save};
use std::path::Path;

const INJECT_PERIOD: usize = 10;
const HARVEST_ATTEMPTS: usize = 2;

fn replay_seed(cycle: usize) -> u64 {
    let step = u64::try_from(cycle).unwrap_or(0);
    step.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x464f_4e4f_4e00_0001
}

fn run_harvest_entry(runtime: &mut TwistRuntime<'_>, entry: &HarvestEntry) -> bool {
    for _ in 0..HARVEST_ATTEMPTS {
        match run_harvest_duel(runtime, entry) {
            Some(reward) if reward > 0 => return true,
            Some(_) => {}
            None => return false,
        }
    }
    false
}

fn run_round(
    runtime: &mut TwistRuntime<'_>,
    harvest_entry: Option<&HarvestEntry>,
    task: &SynthTask,
    hard_task: Option<&SynthTask>,
    hard: &mut HardCases,
) -> (bool, bool) {
    let mut hard_solved = false;
    let harvest_solved = harvest_entry.is_some_and(|entry| run_harvest_entry(runtime, entry));
    if let Some(reward) = run_duel_task(runtime, task) {
        if reward > 0 {
            hard.record_win(&task.name);
        } else {
            hard.record_loss(task);
        }
    }
    if let Some(hard_task) = hard_task
        && let Some(reward) = run_duel_task(runtime, hard_task)
    {
        if reward > 0 {
            hard.record_win(&hard_task.name);
            hard_solved = true;
        } else {
            hard.record_loss(hard_task);
        }
    }
    let mut rng = Lcg::new(replay_seed(runtime.cycle));
    let applied = runtime.replay.distill(&mut *runtime.hemisphere, &mut rng);
    runtime.report.replay_updates = runtime.report.replay_updates.saturating_add(applied);
    (harvest_solved, hard_solved)
}

pub fn run_duel_daemon(root: &Path, iterations: usize) -> OptTwistReport {
    run_duel_daemon_target(root, iterations, TrainTarget::Cpu)
}

pub fn run_duel_daemon_target(
    root: &Path,
    iterations: usize,
    target: TrainTarget,
) -> OptTwistReport {
    let log_path = log_path_for(root);
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut report = OptTwistReport {
        cycles: iterations,
        log_path: log_path.to_string_lossy().into_owned(),
        ..OptTwistReport::default()
    };
    let mut cache = NativeCache::new();
    let mut hemisphere = load_or_seed(root);
    let mut policy = PolicyCache::load(root);
    let mut replay = ReplayBuffer::load(root);
    let mut curriculum = Curriculum::load(root);
    let mut llvm = LlvmOracle::new();
    let mut hard = HardCases::load(root);
    let mut harvest = HarvestQueue::load(root);
    let mut pending_wins = 0_usize;
    let mut gpu = target
        .includes_gpu()
        .then(|| crate::gpu_opt_weights::load_or_seed(root));
    let total = if iterations == 0 {
        usize::MAX
    } else {
        iterations
    };
    for cycle in 0..total {
        let gpu_mode = target.includes_gpu();
        let harvest_entry = if gpu_mode { None } else { harvest.pop_top() };
        let (archetype, difficulty, bits) = curriculum.choose(cycle);
        let task = build_task(&format!("daemon_{cycle}"), archetype, difficulty, bits);
        let hard_task = if hard.len() == 0 {
            None
        } else {
            hard.cases()
                .get(cycle % hard.len())
                .map(|case| case.task.clone())
        };
        let (harvest_solved, hard_solved) = {
            let mut runtime = TwistRuntime {
                cycle,
                hemisphere: &mut hemisphere,
                native: &mut cache,
                policy: &mut policy,
                replay: &mut replay,
                curriculum: &mut curriculum,
                llvm: &mut llvm,
                report: &mut report,
                log_path: &log_path,
                gpu: gpu.as_mut(),
            };
            if gpu_mode {
                run_cycle(&mut runtime);
                (false, false)
            } else {
                run_round(
                    &mut runtime,
                    harvest_entry.as_ref(),
                    &task,
                    hard_task.as_ref(),
                    &mut hard,
                )
            }
        };
        if hard_solved {
            report.hard_solved = report.hard_solved.saturating_add(1);
        }
        if hard_solved || harvest_solved {
            pending_wins = pending_wins.saturating_add(1);
        }
        if let Some(hemisphere_gpu) = gpu.as_ref() {
            crate::gpu_opt_weights::save(root, hemisphere_gpu);
        }
        save(root, &hemisphere);
        policy.save(root);
        replay.save(root);
        curriculum.save(root);
        hard.save(root);
        harvest.save(root);
        if pending_wins >= INJECT_PERIOD {
            if auto_inject_assets(root) {
                report.asset_injections = report.asset_injections.saturating_add(1);
            }
            pending_wins = 0;
        }
    }
    if let Some(hemisphere_gpu) = gpu.as_ref() {
        if crate::gpu_opt_weights::copy_to_assets(root) {
            report.asset_injections = report.asset_injections.saturating_add(1);
        }
        report.gpu_steps = hemisphere_gpu.steps();
    }
    report.native_compiles = cache.compiles;
    report.duel_compiles = llvm.compiles;
    report.hemisphere_steps = hemisphere.steps();
    report.policy_entries = policy.len();
    report.replay_entries = replay.len();
    report.hard_cases = hard.len();
    report
}
