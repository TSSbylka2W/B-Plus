use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use bpc_neuro::distill_data::run_distill;
use std::fmt::Write as _;

pub fn run(epochs: usize, limit: usize, seed: u64) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let report = run_distill(&root, epochs, limit, seed)
        .map_err(|error| CliError::Runtime(format!("neuro distill error: {error}")))?;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro distill: examples={} epochs={} targets={} correct_before={} correct_after={} accuracy_before_milli={} accuracy_after_milli={} loss_before_milli={} loss_after_milli={} updates={} ops={} backend={} golden_updated={}",
        report.examples,
        report.epochs,
        report.targets,
        report.correct_before,
        report.correct_after,
        report.accuracy_before_milli,
        report.accuracy_after_milli,
        report.loss_before_milli,
        report.loss_after_milli,
        report.updates,
        report.ops,
        report.backend,
        report.golden_updated
    );
    write_stdout(out.as_bytes()).map(|()| 0)
}
