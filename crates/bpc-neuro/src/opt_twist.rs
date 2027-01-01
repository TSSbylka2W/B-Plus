pub(crate) mod autotune;
pub(crate) mod harvest;

pub use crate::gpu_opt_train::TrainTarget;
pub use crate::opt_twist_daemon::{run_duel_daemon, run_duel_daemon_target};
pub use crate::opt_twist_scope::{select_program_policy, select_program_policy_with_source};
pub use autotune::auto_tune_program;
pub use harvest::{auto_inject_assets, set_enabled as set_harvest_enabled};
use crate::opt_twist_cache::{PolicyCache, feature_hash};
use crate::opt_twist_curriculum::Curriculum;
use crate::opt_twist_cycle::{TwistRuntime, run_cycle};
use crate::opt_twist_graph::extract_graph;
use crate::opt_twist_hemisphere::Lcg;
use crate::opt_twist_llvm::LlvmOracle;
use crate::opt_twist_log::log_path_for;
use crate::opt_twist_native::NativeCache;
use crate::opt_twist_policy::{best_value_decision, options_for};
use crate::opt_twist_replay::ReplayBuffer;
use crate::opt_twist_weights::{load_or_seed, save};
use bpc_mir::{MirProgram, OptimizeOptions};
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct OptTwistRun {
    pub cycle: usize,
    pub sample: String,
    pub action: String,
    pub status: String,
    pub before: usize,
    pub after: usize,
    pub before_cost: u64,
    pub after_cost: u64,
    pub before_cycles: u64,
    pub after_cycles: u64,
    pub reward: i64,
    pub cached: bool,
    pub detail: String,
}

#[derive(Clone, Debug, Default)]
pub struct OptTwistReport {
    pub cycles: usize,
    pub runs: usize,
    pub ok_runs: usize,
    pub fail_runs: usize,
    pub improved_runs: usize,
    pub worse_runs: usize,
    pub cached_runs: usize,
    pub native_compiles: usize,
    pub value_skips: usize,
    pub learn_updates: usize,
    pub dpo_pairs: usize,
    pub policy_hits: usize,
    pub policy_entries: usize,
    pub replay_stores: usize,
    pub replay_updates: usize,
    pub replay_entries: usize,
    pub synthetic_runs: usize,
    pub duel_runs: usize,
    pub duel_wins: usize,
    pub duel_losses: usize,
    pub duel_compiles: usize,
    pub hard_cases: usize,
    pub hard_solved: usize,
    pub harvest_runs: usize,
    pub harvest_wins: usize,
    pub asset_injections: usize,
    pub gpu_runs: usize,
    pub gpu_verified: usize,
    pub gpu_shared_wins: usize,
    pub gpu_coalesce_wins: usize,
    pub gpu_updates: usize,
    pub gpu_steps: u64,
    pub gpu_best_ms: f64,
    pub gpu_unavailable: bool,
    pub curriculum_updates: usize,
    pub hemisphere_steps: u64,
    pub reward_total: i64,
    pub before_total: usize,
    pub after_total: usize,
    pub before_cost_total: u64,
    pub after_cost_total: u64,
    pub log_path: String,
    pub entries: Vec<OptTwistRun>,
}

pub fn harvest_queue_len(root: &Path) -> usize {
    harvest::HarvestQueue::load(root).len()
}

pub fn run_opt_twist(root: &Path, cycles: usize) -> OptTwistReport {
    run_opt_twist_target(root, cycles, crate::gpu_opt_train::TrainTarget::Cpu)
}

pub fn run_opt_twist_target(
    root: &Path,
    cycles: usize,
    target: crate::gpu_opt_train::TrainTarget,
) -> OptTwistReport {
    let total_cycles = cycles.max(1);
    let log_path = log_path_for(root);
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut report = OptTwistReport {
        cycles: total_cycles,
        log_path: log_path.to_string_lossy().into_owned(),
        ..OptTwistReport::default()
    };
    let mut cache = NativeCache::new();
    let mut hemisphere = load_or_seed(root);
    let mut policy = PolicyCache::load(root);
    let mut replay = ReplayBuffer::load(root);
    let mut curriculum = Curriculum::load(root);
    let mut llvm = LlvmOracle::new();
    let mut gpu = target
        .includes_gpu()
        .then(|| crate::gpu_opt_weights::load_or_seed(root));
    for cycle in 0..total_cycles {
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
        run_cycle(&mut runtime);
    }
    if let Some(hemisphere_gpu) = gpu.as_ref() {
        crate::gpu_opt_weights::save(root, hemisphere_gpu);
        if crate::gpu_opt_weights::copy_to_assets(root) {
            report.asset_injections = report.asset_injections.saturating_add(1);
        }
        report.gpu_steps = hemisphere_gpu.steps();
    }
    save(root, &hemisphere);
    policy.save(root);
    replay.save(root);
    curriculum.save(root);
    report.native_compiles = cache.compiles;
    report.duel_compiles = llvm.compiles;
    report.hemisphere_steps = hemisphere.steps();
    report.policy_entries = policy.len();
    report.replay_entries = replay.len();
    report
}

pub fn select_options(root: &Path, program: &MirProgram) -> OptimizeOptions {
    let graph = extract_graph(program);
    let key = feature_hash(&graph.signature());
    let mut cache = PolicyCache::load(root);
    if let Some(entry) = cache.lookup(key) {
        return options_for(&entry.choices);
    }
    let hemisphere = load_or_seed(root);
    let mut rng = Lcg::new(key ^ 0x4541_524c_5900_0001);
    let decision = best_value_decision(&hemisphere, &graph, &mut rng);
    options_for(&decision.choices)
}
