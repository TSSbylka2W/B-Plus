use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use bpc_neuro::opt_twist::{OptTwistReport, run_duel_daemon as run_daemon, run_opt_twist};
use std::fmt::Write as _;

pub fn run(cycles: usize) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let report = run_opt_twist(&root, cycles);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro opt-twist: cycles={} runs={} ok={} fail={} improved={} worse={} cached={} native_compiles={} value_skips={} learn={} dpo={} policy_hits={} policy_entries={} replay_stores={} replay_updates={} replay_entries={} synthetic={} duel_runs={} duel_wins={} duel_losses={} duel_compiles={} curriculum={} steps={} reward={} before_cost={} after_cost={}",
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
        report.policy_hits,
        report.policy_entries,
        report.replay_stores,
        report.replay_updates,
        report.replay_entries,
        report.synthetic_runs,
        report.duel_runs,
        report.duel_wins,
        report.duel_losses,
        report.duel_compiles,
        report.curriculum_updates,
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

fn format_report(prefix: &str, report: &OptTwistReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{prefix}: cycles={} runs={} ok={} fail={} improved={} worse={} cached={} native_compiles={} value_skips={} learn={} dpo={} policy_hits={} policy_entries={} replay_stores={} replay_updates={} replay_entries={} synthetic={} duel_runs={} duel_wins={} duel_losses={} duel_compiles={} hard_cases={} hard_solved={} harvest_runs={} harvest_wins={} injections={} curriculum={} steps={} reward={} before_cost={} after_cost={}",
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
        report.policy_hits,
        report.policy_entries,
        report.replay_stores,
        report.replay_updates,
        report.replay_entries,
        report.synthetic_runs,
        report.duel_runs,
        report.duel_wins,
        report.duel_losses,
        report.duel_compiles,
        report.hard_cases,
        report.hard_solved,
        report.harvest_runs,
        report.harvest_wins,
        report.asset_injections,
        report.curriculum_updates,
        report.hemisphere_steps,
        report.reward_total,
        report.before_cost_total,
        report.after_cost_total
    );
    let _ = writeln!(out, "log={}", report.log_path);
    out
}

pub fn run_duel_daemon(iterations: usize) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let report = run_daemon(&root, iterations);
    let out = format_report("neuro duel-daemon", &report);
    write_stdout(out.as_bytes()).map(|()| 0)
}
