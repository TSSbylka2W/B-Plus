use crate::error::CliError;
use crate::pipeline;
use bpc_diagnostics::{Diagnostic, Edit, FixSafety, apply_edits};
use std::fs;

const MAX_ROUNDS: usize = 8;

pub fn fix_file(path: &str) -> Result<(String, String), CliError> {
    let source = fs::read_to_string(path)
        .map_err(|error| CliError::io(format!("cannot read `{path}`: {error}")))?;
    let (fixed, _applied) = fix_source(&source, path);
    Ok((source, fixed))
}

pub fn fix_source(source: &str, file: &str) -> (String, Vec<String>) {
    let mut current = source.to_owned();
    let mut applied = Vec::new();
    for _ in 0..MAX_ROUNDS {
        let Err(diagnostics) = pipeline::frontend(&current, file) else {
            break;
        };
        let Some((fixed, titles)) = apply_safe_fixes(&current, &diagnostics, file) else {
            break;
        };
        if fixed == current {
            break;
        }
        current = fixed;
        applied.extend(titles);
    }
    (current, applied)
}

fn apply_safe_fixes(
    source: &str,
    diagnostics: &[Diagnostic],
    file: &str,
) -> Option<(String, Vec<String>)> {
    let mut sorted: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.file() == Some(file))
        .collect();
    sorted.sort_by(|left, right| left.cmp_deterministic(right));
    let mut selected: Vec<Edit> = Vec::new();
    let mut titles = Vec::new();
    for diagnostic in sorted {
        let Some(fix) = diagnostic
            .fixes()
            .iter()
            .find(|fix| fix.safety() == FixSafety::Safe)
        else {
            continue;
        };
        let mut trial = selected.clone();
        trial.extend_from_slice(fix.edits());
        if apply_edits(source, &trial).is_ok() {
            selected = trial;
            titles.push(fix.title().to_owned());
        }
    }
    if selected.is_empty() {
        return None;
    }
    let fixed = apply_edits(source, &selected).ok()?;
    Some((fixed, titles))
}
