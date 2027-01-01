use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use bpc_neuro::opt_twist::run_opt_twist;
use std::fmt::Write as _;

pub fn run(cycles: usize) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let report = run_opt_twist(&root, cycles);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro opt-twist: cycles={} runs={} ok={} fail={} improved={} worse={} cached={} native_compiles={} value_skips={} learn={} dpo={} steps={} reward={} before_cost={} after_cost={}",
        report.cycles,
        report.runs,
        report.ok_runs,
        report.fail_runs,
        report.improved_runs,
        report.worse_runs,
        report.cached_runs,
        report.native_compiles,
        report.value_skips,
        report.learn_updates,
        report.dpo_pairs,
        report.hemisphere_steps,
        report.reward_total,
        report.before_cost_total,
        report.after_cost_total
    );
    for entry in &report.entries {
        let _ = writeln!(
            out,
            "cycle={} sample={} action={} status={} cycles_before={} cycles_after={} reward={} cached={} detail={}",
            entry.cycle,
            entry.sample,
            entry.action,
            entry.status,
            entry.before_cycles,
            entry.after_cycles,
            entry.reward,
            entry.cached,
            entry.detail
        );
    }
    let _ = writeln!(out, "log={}", report.log_path);
    write_stdout(out.as_bytes()).map(|()| 0)
}
