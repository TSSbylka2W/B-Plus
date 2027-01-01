use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use bpc_neuro::live::{LiveConfig, run_live};
use std::fmt::Write as _;

pub struct LiveOptions {
    pub cycles: usize,
    pub interval_ms: usize,
    pub pause_poll_ms: usize,
    pub auto_train: bool,
    pub auto_rounds: usize,
    pub auto_tasks: usize,
    pub auto_batch: usize,
    pub auto_iterations: usize,
    pub auto_samples: usize,
    pub auto_seed: u64,
    pub say: Option<String>,
}

pub fn run(options: &LiveOptions) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let config = LiveConfig {
        cycles: options.cycles,
        interval_ms: u64::try_from(options.interval_ms).unwrap_or(u64::MAX),
        pause_poll_ms: u64::try_from(options.pause_poll_ms).unwrap_or(u64::MAX),
        auto_train: options.auto_train,
        auto_rounds: options.auto_rounds,
        auto_tasks: options.auto_tasks,
        auto_batch: options.auto_batch,
        auto_iterations: options.auto_iterations,
        auto_samples: options.auto_samples,
        auto_seed: options.auto_seed,
        say: options.say.iter().cloned().collect(),
        ..LiveConfig::default()
    };
    let report = run_live(&root, &config)
        .map_err(|error| CliError::Runtime(format!("neuro live error: {error}")))?;
    let mut out = String::new();
    if options.say.is_some() {
        if !report.last_voice.is_empty() {
            let _ = writeln!(out, "{}", report.last_voice);
        }
        if !report.initiative_message.is_empty() {
            let _ = writeln!(out, "{}", report.initiative_message);
        }
        if !report.voice_error.is_empty() {
            let _ = writeln!(out, "voice_error={}", report.voice_error);
        }
        return write_stdout(out.as_bytes()).map(|()| 0);
    }
    let _ = writeln!(
        out,
        "neuro live: cycles={} paused_cycles={} rollback_cycles={} deliberations={} consolidations={} stdp_updates={} last_goal={}",
        report.cycles,
        report.paused_cycles,
        report.rollback_cycles,
        report.deliberations,
        report.consolidations,
        report.stdp_updates,
        report.last_goal
    );
    let _ = writeln!(
        out,
        "neuro live repo: runs={} task={} modules={} passed={} failed={} elapsed_ms={} vault_nodes={} rollbacks={} error={}",
        report.repo_runs,
        report.repo_task,
        report.repo_modules,
        report.repo_passed,
        report.repo_failed,
        report.repo_elapsed_ms,
        report.repo_vault_nodes,
        report.repo_rollbacks,
        report.repo_error
    );
    if options.auto_train {
        let _ = writeln!(
            out,
            "neuro live auto-train: rounds={} weak={} tasks={} passed={} stdp_updates={} before_nn={} after_nn={} rollbacks={} golden_updates={} saved={} error={}",
            report.auto_rounds,
            report.auto_weak,
            report.auto_tasks,
            report.auto_passed,
            report.auto_stdp_updates,
            report.auto_before_nn,
            report.auto_after_nn,
            report.auto_rollbacks,
            report.auto_golden_updates,
            report.auto_saved_weights,
            report.auto_error
        );
    }
    if !report.initiative_message.is_empty() {
        let _ = writeln!(out, "initiative={}", report.initiative_message);
    }
    write_stdout(out.as_bytes()).map(|()| 0)
}
