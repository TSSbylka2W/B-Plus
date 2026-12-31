use crate::error::CliError;
use crate::native::write_stdout;
use crate::neuro_cmd::workspace_root;
use bpc_neuro::native_sft::train_sft_file;
use std::fmt::Write as _;

pub fn run(epochs: usize, limit: usize) -> Result<u8, CliError> {
    let root = workspace_root()?;
    let path = root.join(".bpc/neuro_7d_brain.bin");
    let report = train_sft_file(&path, limit, epochs)
        .map_err(|error| CliError::Runtime(format!("native sft error: {error}")))?;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "native sft: examples={} epochs={} targets={} response_tokens={} plane_updates={} changed_bits={} transition_updates={} resonance_before_milli={} resonance_after_milli={} decoder_steps={} decoder_loss_milli={} decoder_accuracy_milli={}",
        report.examples,
        report.epochs,
        report.targets,
        report.response_tokens,
        report.plane_updates,
        report.changed_bits,
        report.transition_updates,
        report.resonance_before_milli,
        report.resonance_after_milli,
        report.decoder_steps,
        report.decoder_loss_milli,
        report.decoder_accuracy_milli
    );
    let _ = writeln!(out, "saved {}", path.display());
    write_stdout(out.as_bytes()).map(|()| 0)
}
