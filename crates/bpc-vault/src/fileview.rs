use crate::imports::extract_imports;
use crate::linecheck::{comment_lines, comment_warning, line_warning};
use crate::sigscan::{SignatureSpan, extract_signature_spans};
use crate::tests_links::related_tests;
use crate::text::clip_chars;
use crate::treebody::MAX_RANGE_LINES;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const FILE_LIMIT_CHARS: usize = 32_000;
const RANGE_LIMIT_CHARS: usize = 32_000;
const MAX_SOURCE_LINES: usize = 300;
const MAX_FOCUS_LINES: usize = 120;
const MAX_SIGNATURES: usize = 24;
const MAX_FN_LINES: usize = 100;

pub fn parse_line_range(raw: &str) -> Option<(usize, usize)> {
    let trimmed = raw.trim();
    for separator in ["..", "-", ":"] {
        let Some((left, right)) = trimmed.split_once(separator) else {
            continue;
        };
        let start = left.trim().parse::<usize>().ok()?;
        let end = right.trim().parse::<usize>().ok()?;
        if start >= 1 && end >= start {
            return Some((start, end));
        }
    }
    None
}

fn resolve_file(root: &Path, requested: &str) -> Result<(PathBuf, String), String> {
    let raw = requested.trim();
    if raw.is_empty() {
        return Err("`path` must not be empty".to_owned());
    }
    let root_canon = fs::canonicalize(root).map_err(|error| {
        format!(
            "cannot resolve workspace root `{}`: {error}",
            root.display()
        )
    })?;
    let candidate = Path::new(raw);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root_canon.join(candidate)
    };
    let full =
        fs::canonicalize(&joined).map_err(|error| format!("cannot resolve `{raw}`: {error}"))?;
    if !full.starts_with(&root_canon) {
        return Err(format!("path `{raw}` is outside the workspace root"));
    }
    if !full.is_file() {
        return Err(format!("`{raw}` is not a file"));
    }
    let relative = full
        .strip_prefix(&root_canon)
        .unwrap_or(&full)
        .to_string_lossy()
        .replace('\\', "/");
    Ok((full, relative))
}

fn fn_name(signature: &str) -> Option<&str> {
    let start = signature.find("fn ")? + 3;
    let rest = signature.get(start..)?;
    let end = rest
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .unwrap_or(rest.len());
    let name = rest.get(..end)?;
    if name.is_empty() { None } else { Some(name) }
}

fn example_call(lines: &[&str], signatures: &[SignatureSpan]) -> Option<String> {
    for signature in signatures {
        let Some(name) = fn_name(&signature.text) else {
            continue;
        };
        let needle = format!("{name}(");
        let declaration = format!("fn {name}(");
        for (index, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("fn ")
                || trimmed.starts_with("pub ")
                || trimmed.starts_with("pub(crate) ")
                || trimmed.contains(&declaration)
            {
                continue;
            }
            if trimmed.contains(&needle) {
                return Some(format!("L{}: {}", index + 1, clip_chars(trimmed, 150)));
            }
        }
    }
    None
}

fn numbered_range(lines: &[&str], start: usize, end: usize) -> String {
    if start == 0 || end < start {
        return String::new();
    }
    let last = end.min(lines.len());
    let mut out = String::new();
    for (index, line) in lines.iter().enumerate().take(last).skip(start - 1) {
        if !out.is_empty() {
            out.push('\n');
        }
        let _ = write!(out, "L{}: {line}", index + 1);
    }
    out
}

fn focus_span<'a>(signatures: &'a [SignatureSpan], focus: &str) -> Option<&'a SignatureSpan> {
    let needle = focus.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    signatures.iter().find(|span| {
        span.text.to_lowercase().contains(&needle)
            || fn_name(&span.text).is_some_and(|name| name.eq_ignore_ascii_case(&needle))
    })
}

fn signature_block(signatures: &[SignatureSpan]) -> Vec<String> {
    let mut out = Vec::new();
    for (index, span) in signatures.iter().enumerate() {
        if index >= MAX_SIGNATURES {
            let remaining = signatures.len().saturating_sub(index);
            out.push(format!(
                "  ... {remaining} more signatures; use lines=\"a..b\""
            ));
            break;
        }
        out.push(format!(
            "  L{}..{} {}",
            span.start,
            span.end,
            clip_chars(&span.text, 280)
        ));
    }
    out
}

fn file_symbols(signatures: &[SignatureSpan]) -> Vec<String> {
    let names: BTreeSet<String> = signatures
        .iter()
        .filter_map(|span| fn_name(&span.text))
        .filter(|name| name.chars().count() >= 3)
        .map(str::to_owned)
        .collect();
    names.into_iter().collect()
}

fn append_test_lines(out: &mut String, root: &Path, signatures: &[SignatureSpan]) {
    let symbols = file_symbols(signatures);
    let tests = related_tests(root, &symbols, 3);
    if tests.is_empty() {
        return;
    }
    let _ = writeln!(out, "tests:");
    for item in tests {
        let _ = writeln!(out, "  {item}");
    }
}

pub fn file_briefing(
    root: &Path,
    requested: &str,
    focus: Option<&str>,
    range_raw: Option<&str>,
) -> Result<String, String> {
    file_briefing_mode(root, requested, focus, range_raw, None)
}

fn append_header_warnings(
    out: &mut String,
    relative: &str,
    line_count: usize,
    source: &str,
    signatures: &[SignatureSpan],
) {
    if let Some(warning) = line_warning(relative, line_count) {
        let _ = writeln!(out, "{warning}");
    }
    if let Some(warning) = comment_warning(relative, comment_lines(source)) {
        let _ = writeln!(out, "{warning}");
    }
    for span in signatures {
        let span_lines = span.end.saturating_sub(span.start).saturating_add(1);
        if span.text.contains("fn ") && span_lines > MAX_FN_LINES {
            let name = fn_name(&span.text).unwrap_or("fn");
            let _ = writeln!(
                out,
                "WARN: fn {name} L{}..{} {span_lines}/{MAX_FN_LINES} lines",
                span.start, span.end
            );
        }
    }
}
mod fileview_ext1;
pub use self::fileview_ext1::*;
