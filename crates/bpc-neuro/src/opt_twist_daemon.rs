use crate::opt_twist::OptTwistReport;
use crate::opt_twist_cache::PolicyCache;
use crate::opt_twist_curriculum::Curriculum;
use crate::opt_twist_cycle::{TwistRuntime, run_duel_task};
use crate::opt_twist_hard_cases::HardCases;
use crate::opt_twist_hemisphere::Lcg;
use crate::opt_twist_llvm::LlvmOracle;
use crate::opt_twist_log::log_path_for;
use crate::opt_twist_native::NativeCache;
use crate::opt_twist_replay::ReplayBuffer;
use crate::opt_twist_synth::build_task;
use crate::opt_twist_weights::{load_or_seed, save};
use std::path::Path;

fn replay_seed(cycle: usize) -> u64 {
    let step = u64::try_from(cycle).unwrap_or(0);
    step.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x464f_4e4f_4e00_0001
}

pub fn run_duel_daemon(root: &Path, iterations: usize) -> OptTwistReport {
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
    let total = if iterations == 0 {
        usize::MAX
    } else {
        iterations
    };
    for cycle in 0..total {
        let (archetype, difficulty, bits) = curriculum.choose(cycle);
        let task = build_task(&format!("daemon_{cycle}"), archetype, difficulty, bits);
        let hard_task = if hard.len() == 0 {
            None
        } else {
            hard.cases()
                .get(cycle % hard.len())
                .map(|case| case.task.clone())
        };
        let mut hard_solved = false;
        {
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
            };
            if let Some(reward) = run_duel_task(&mut runtime, &task) {
                if reward > 0 {
                    hard.record_win(&task.name);
                } else {
                    hard.record_loss(&task);
                }
            }
            if let Some(hard_task) = hard_task.as_ref()
                && let Some(reward) = run_duel_task(&mut runtime, hard_task)
            {
                if reward > 0 {
                    hard.record_win(&hard_task.name);
                    hard_solved = true;
                } else {
                    hard.record_loss(hard_task);
                }
            }
            let mut rng = Lcg::new(replay_seed(cycle));
            let applied = runtime.replay.distill(&mut *runtime.hemisphere, &mut rng);
            runtime.report.replay_updates = runtime.report.replay_updates.saturating_add(applied);
        }
        if hard_solved {
            report.hard_solved = report.hard_solved.saturating_add(1);
        }
        save(root, &hemisphere);
        policy.save(root);
        replay.save(root);
        curriculum.save(root);
        hard.save(root);
    }
    report.native_compiles = cache.compiles;
    report.duel_compiles = llvm.compiles;
    report.hemisphere_steps = hemisphere.steps();
    report.policy_entries = policy.len();
    report.replay_entries = replay.len();
    report.hard_cases = hard.len();
    report
}
