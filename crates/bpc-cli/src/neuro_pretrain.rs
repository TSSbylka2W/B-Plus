use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use bpc_neuro::pretrain::pretrain_file;
use std::fmt::Write as _;
use std::path::Path;

pub fn run(
    corpus: &str,
    max_bytes: usize,
    steps: usize,
    vocab: usize,
) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let brain_path = root.join(".bpc/neuro_7d_brain.bin");
    let corpus_path = Path::new(corpus);
    if !corpus_path.exists() {
        return Err(CliError::Runtime(format!(
            "neuro pretrain: corpus path does not exist: {corpus}"
        )));
    }
    let report = pretrain_file(&brain_path, corpus_path, max_bytes, steps, vocab)
        .map_err(|error| CliError::Runtime(format!("pretrain error: {error}")))?;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro pretrain: files={} bytes={} corpus_tokens={} kept_tokens={} vocab={} windows={} updates={} targets={} loss_milli={} accuracy_milli={} before_milli={} after_milli={}",
        report.files,
        report.bytes,
        report.corpus_tokens,
        report.kept_tokens,
        report.vocab_size,
        report.windows,
        report.updates,
        report.steps,
        report.loss_milli,
        report.accuracy_milli,
        report.before_milli,
        report.after_milli
    );
    if report.steps > 0 {
        let _ = writeln!(out, "saved {}", brain_path.display());
    } else {
        let _ = writeln!(out, "no training steps executed");
    }
    write_stdout(out.as_bytes()).map(|()| 0)
}
