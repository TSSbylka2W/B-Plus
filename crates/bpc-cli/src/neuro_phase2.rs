use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use bpc_neuro::phase2::{Phase2Config, run_phase2};
use std::fmt::Write as _;

pub fn run(tasks: usize, batch: usize, iterations: usize, clippy: bool) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let config = Phase2Config {
        batch,
        iterations,
        max_tasks: tasks,
        clippy,
        ..Phase2Config::default()
    };
    let report = run_phase2(&root, &config)
        .map_err(|error| CliError::Runtime(format!("neuro phase2 error: {error}")))?;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro phase2: tasks={} bplus_tasks={} rust_tasks={} passed={} failed={} clippy_checked={} clippy_passed={} stdp_updates={} total_iterations={} backend={} elapsed_ms={}",
        report.tasks,
        report.bplus_tasks,
        report.rust_tasks,
        report.passed,
        report.failed,
        report.clippy_checked,
        report.clippy_passed,
        report.stdp_updates,
        report.total_iterations,
        report.backend,
        report.elapsed_ms
    );
    let _ = writeln!(
        out,
        "formula seeds={} variants={} verified={} improved={} saved={} best_reward={} stdp_updates={} backend={}",
        report.formula_seeds,
        report.formula_variants,
        report.formula_verified,
        report.formula_improved,
        report.formula_saved,
        report.formula_best_reward_milli,
        report.formula_stdp_updates,
        report.formula_backend
    );
    let _ = writeln!(out, "saved {}", report.saved_weights);
    for item in &report.results {
        let _ = writeln!(
            out,
            "task[{}] language={} name={} success={} iterations={} reward={} stdp_updates={} clippy={}/{} diagnostics={}",
            item.index,
            item.language.label(),
            item.name,
            item.success,
            item.iterations,
            item.best_reward_milli,
            item.stdp_updates,
            if item.clippy_checked {
                "checked"
            } else {
                "skipped"
            },
            if item.clippy_passed {
                "passed"
            } else {
                "failed"
            },
            item.diagnostics.replace('\n', " | ")
        );
    }
    write_stdout(out.as_bytes()).map(|()| u8::from(report.failed > 0))
}
