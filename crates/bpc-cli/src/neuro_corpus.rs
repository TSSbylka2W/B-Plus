use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use bpc_neuro::corpus_gen::{generate_bplus_corpus, generated_dir};
use std::fmt::Write as _;

pub fn run(count: usize) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let dir = generated_dir(&root);
    let report = generate_bplus_corpus(&dir, count)
        .map_err(|error| CliError::Runtime(format!("neuro corpus error: {error}")))?;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "neuro corpus: requested={} written={} rejected={} dir={} first_error={}",
        report.requested, report.written, report.rejected, report.dir, report.first_error
    );
    write_stdout(out.as_bytes()).map(|()| u8::from(report.rejected > 0))
}
