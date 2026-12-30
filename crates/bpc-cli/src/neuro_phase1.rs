use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use bpc_neuro::phase1::{Phase1Config, train_phase1};
use std::fmt::Write as _;

pub fn run(docs: usize, samples: usize, neurons: usize, batch: usize) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let config = Phase1Config {
        neurons,
        max_docs: docs,
        max_samples: samples,
        eval_batch: batch,
        ..Phase1Config::default()
    };
    let report = train_phase1(&root, &config)
        .map_err(|error| CliError::Runtime(format!("neuro phase1 error: {error}")))?;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro phase1: docs={} rust_docs={} bplus_docs={} rustup_docs={} generated_docs={} tokens={} samples={} layers={} params={} neurons={} updates={} spikes={} active_ppm={} eligibility_peak={} backend={} elapsed_ms={}",
        report.docs,
        report.rust_docs,
        report.bplus_docs,
        report.rustup_docs,
        report.generated_docs,
        report.tokens,
        report.samples,
        report.layers,
        report.params,
        neurons,
        report.updates,
        report.total_spikes,
        report.active_ratio_ppm,
        report.eligibility_peak,
        report.backend,
        report.elapsed_ms
    );
    let _ = writeln!(out, "saved {}", report.saved_weights);
    write_stdout(out.as_bytes()).map(|()| 0)
}
