use crate::error::CliError;
use crate::native::write_stdout;
use bpc_neuro::brain_ask::{AskResult, ask as run_ask};
use bpc_neuro::domain_prune::workspace_calibration;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub fn calibrate(root: Option<&str>) -> Result<(), CliError> {
    let root = root.unwrap_or(".");
    let calibration = workspace_calibration(Path::new(root))
        .map_err(|error| CliError::Runtime(error.to_string()))?;
    let counts = calibration.source_counts();
    let coverage = calibration.terminal_coverage();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "sources rust_compiler={} std_bplus={} rust_src={} terminal={}",
        counts.rust_compiler, counts.std_bplus, counts.rust_src, counts.terminal
    );
    let _ = writeln!(
        out,
        "terminal_coverage windows={} linux={} macos={} common={}",
        coverage.windows, coverage.linux, coverage.macos, coverage.common
    );
    let _ = writeln!(out, "terminal_segments={}", counts.terminal);
    write_stdout(out.as_bytes())
}

fn one_line(text: &str, limit: usize) -> String {
    text.chars()
        .take(limit)
        .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
        .collect()
}

fn format_tokens(tokens: &[bpc_neuro::brain_ask::GeneratedToken]) -> String {
    let mut out = String::new();
    for token in tokens {
        if !out.is_empty() {
            out.push_str(", ");
        }
        let _ = write!(
            out,
            "{}|{}|{:.3}",
            token.id,
            one_line(&token.text, 24),
            token.score
        );
    }
    out
}

fn render_ask(result: &AskResult) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "backend={} lanes={} batch=1",
        result.backend, result.lanes
    );
    let _ = writeln!(
        out,
        "prompt_tokens={:?} context_tokens={} vault_nodes={}",
        result.prompt_tokens, result.context_tokens, result.vault_nodes
    );
    let _ = writeln!(out, "top=[{}]", format_tokens(&result.top));
    let _ = writeln!(out, "generated=[{}]", format_tokens(&result.generated));
    let _ = writeln!(out, "answer={}", one_line(&result.answer, 240));
    out
}

pub fn ask(
    query: &str,
    brain: Option<&str>,
    root: Option<&str>,
    max_new: usize,
) -> Result<(), CliError> {
    let root_path = root.map_or_else(
        || std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        PathBuf::from,
    );
    let brain_path = brain.map_or_else(
        || root_path.join(".bpc").join("neuro_7d_brain.bin"),
        PathBuf::from,
    );
    let result = run_ask(&brain_path, &root_path, query, max_new)
        .map_err(|error| CliError::Runtime(error.to_string()))?;
    write_stdout(render_ask(&result).as_bytes())
}
