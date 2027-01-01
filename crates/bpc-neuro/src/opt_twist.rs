use crate::opt_twist_cycle::run_cycle;
use crate::opt_twist_log::log_path_for;
use crate::opt_twist_native::NativeCache;
use crate::opt_twist_weights::{load_or_seed, save};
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
    pub hemisphere_steps: u64,
    pub reward_total: i64,
    pub before_total: usize,
    pub after_total: usize,
    pub before_cost_total: u64,
    pub after_cost_total: u64,
    pub log_path: String,
    pub entries: Vec<OptTwistRun>,
}

pub fn run_opt_twist(root: &Path, cycles: usize) -> OptTwistReport {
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
    for cycle in 0..total_cycles {
        run_cycle(cycle, &mut hemisphere, &mut cache, &mut report, &log_path);
    }
    save(root, &hemisphere);
    report.native_compiles = cache.compiles;
    report.hemisphere_steps = hemisphere.steps();
    report
}
