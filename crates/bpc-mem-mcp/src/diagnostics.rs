use crate::facts::store_tool;
use crate::memory::context_tool;
use bpc_vault::MAX_NOTE_CHARS;
use std::collections::BTreeSet;

fn extract_codes(output: &str) -> Vec<String> {
    let bytes = output.as_bytes();
    let mut codes = BTreeSet::new();
    let mut index = 0_usize;
    while index + 5 <= bytes.len() {
        let slice = bytes.get(index..index + 5).unwrap_or_default();
        let is_code = matches!(slice.first(), Some(b'e' | b'E'))
            && slice.get(1) == Some(&b'0')
            && slice.iter().skip(2).all(u8::is_ascii_digit);
        if is_code {
            if let Ok(code) = std::str::from_utf8(slice) {
                codes.insert(code.to_ascii_uppercase());
            }
            index += 5;
            continue;
        }
        index += 1;
    }
    codes.into_iter().collect()
}

fn clip(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }
    let mut out: String = trimmed.chars().take(max_chars.saturating_sub(3)).collect();
    out.push_str("...");
    out
}

fn extract_location(output: &str) -> Option<String> {
    for raw in output.split_whitespace() {
        let token = raw.trim_matches(|ch: char| {
            !(ch.is_ascii_alphanumeric() || matches!(ch, '/' | '\\' | '_' | '-' | '.' | ':'))
        });
        let found = token
            .find(".rs:")
            .map(|index| (index, 3))
            .or_else(|| token.find(".bplus:").map(|index| (index, 6)));
        let Some((index, ext_len)) = found else {
            continue;
        };
        let path = &token[..index + ext_len];
        let rest = &token[index + ext_len + 1..];
        let Some(line) = rest
            .split(':')
            .next()
            .and_then(|part| part.parse::<usize>().ok())
        else {
            continue;
        };
        if path.contains('/') || path.contains('\\') {
            let normalized = path.replace('\\', "/");
            return Some(format!("{normalized}:{line}"));
        }
    }
    None
}

fn push_unique(out: &mut Vec<String>, name: &str) {
    let name = name.trim();
    if !name.is_empty() && name != "main" && !out.iter().any(|item| item == name) {
        out.push(name.to_owned());
    }
}

fn extract_test_names(output: &str) -> Vec<String> {
    let mut names = Vec::new();
    for raw in output.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("test ")
            && rest.ends_with("FAILED")
            && let Some((name, _)) = rest.split_once(" ... ")
        {
            push_unique(&mut names, name);
        }
        if let Some(rest) = line.strip_prefix("---- ")
            && let Some((name, _)) = rest.split_once(" stdout ----")
        {
            push_unique(&mut names, name);
        }
        if let Some(index) = line.find("thread '")
            && let Some(rest) = line.get(index + 8..)
            && let Some((name, tail)) = rest.split_once("' panicked")
            && tail.starts_with(" at ")
        {
            push_unique(&mut names, name);
        }
    }
    names
}

fn looks_like_test_failure(output: &str) -> bool {
    output.contains("panicked at ")
        || output.contains("test result: FAILED")
        || output.contains("assertion") && (output.contains("failed") || output.contains("FAILED"))
}

fn extract_lint_label(output: &str) -> String {
    for raw in output.lines() {
        let line = raw.trim();
        if let Some(index) = line.find("clippy::") {
            let rest = &line[index..];
            let end = rest
                .find(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | ':' | '-')))
                .unwrap_or(rest.len());
            let label = &rest[..end];
            if label.len() > 8 {
                return label.to_owned();
            }
        }
    }
    for raw in output.lines() {
        let line = raw.trim();
        let kind = line.starts_with("error")
            && (line == "error" || line.starts_with("error:") || line.starts_with("error["));
        let warn = line.starts_with("warning");
        if kind || warn {
            return clip(line, 80);
        }
    }
    "rustc/clippy diagnostic".to_owned()
}

fn append_context(message: &mut String, target: &str, cap: usize) {
    let Ok(text) = context_tool(target) else {
        return;
    };
    message.push_str("\n\n");
    message.push_str(&clip(&text, cap));
}

pub fn ingest_tool(
    output: &str,
    fix: Option<&str>,
    domain: Option<&str>,
) -> Result<String, String> {
    if output.trim().is_empty() {
        return Err("`output` must not be empty".to_owned());
    }
    let codes = extract_codes(output);
    let had_codes = !codes.is_empty();
    let tests = extract_test_names(output);
    let test_failure = looks_like_test_failure(output) || !tests.is_empty();
    let location = extract_location(output);
    if !had_codes && !test_failure && location.is_none() {
        return Err(
            "no E0xxx codes, test failures, or file:line diagnostics found in compiler output"
                .to_owned(),
        );
    }
    let default_domain = if !had_codes && test_failure {
        "testing"
    } else {
        "errors"
    };
    let layer_domain = domain
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(default_domain);
    let symptom = clip(output, 420);
    let resolution = fix.filter(|value| !value.trim().is_empty()).map_or_else(
        || "apply the documented strict rule and rerun check".to_owned(),
        |value| clip(value, 300),
    );
    let mut stored = Vec::new();
    for code in codes {
        let fact = format!(
            "Симптом -> Причина -> Как проверять [{code}]: {symptom} -> compiler-in-the-loop fix: {resolution} -> rerun bpc check / cargo test and sync_tree"
        );
        let compact = clip(&fact, MAX_NOTE_CHARS);
        let _ = store_tool(&compact, layer_domain)?;
        stored.push(code);
    }
    if stored.is_empty() {
        let (label, cause, tail) = if test_failure {
            let label = tests
                .first()
                .cloned()
                .unwrap_or_else(|| "test failure".to_owned());
            (
                label,
                "test panic or assertion failure",
                "rerun cargo test and sync_tree",
            )
        } else {
            let label = extract_lint_label(output);
            (
                label,
                "rustc/clippy diagnostic",
                "rerun cargo clippy -- -D warnings / cargo check and sync_tree",
            )
        };
        let fact = format!(
            "Симптом -> Причина -> Как проверять [{label}]: {symptom} -> {cause}: {resolution} -> {tail}"
        );
        let compact = clip(&fact, MAX_NOTE_CHARS);
        let _ = store_tool(&compact, layer_domain)?;
        stored.push(label);
    }
    let kind = if had_codes {
        "diagnostic code(s)"
    } else if test_failure {
        "test failure(s)"
    } else {
        "lint/compiler diagnostic(s)"
    };
    let mut message = format!(
        "ingested {} {kind}: {}\nexamples attached to domain `{layer_domain}` and searchable from mem7d_briefing",
        stored.len(),
        stored.join(", ")
    );
    if had_codes && let Some(code) = stored.first() {
        append_context(&mut message, code, 3200);
    }
    if let Some(location) = location {
        append_context(&mut message, &location, 3200);
    }
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::{
        extract_codes, extract_lint_label, extract_location, extract_test_names,
        looks_like_test_failure,
    };

    #[test]
    fn extracts_unique_upper_codes() {
        let codes =
            extract_codes("error[E0584]: shared scratch; see e0584 and E0538, ignore E0xx1");
        assert_eq!(codes, vec!["E0538".to_owned(), "E0584".to_owned()]);
    }

    #[test]
    fn extracts_first_diagnostic_location() {
        let text =
            "error[E0310]: bad type\n --> crates/bpc-typecheck/src/checker/aggregate.rs:45:12\n";
        assert_eq!(
            extract_location(text),
            Some("crates/bpc-typecheck/src/checker/aggregate.rs:45".to_owned())
        );
        assert_eq!(extract_location("no location here"), None);
    }

    #[test]
    fn extracts_test_failure_names_and_panics() {
        let text = "running 2 tests\ntest tests::ok ... ok\ntest tests::bad ... FAILED\n---- tests::bad stdout ----\nthread 'tests::bad' panicked at crates/demo/tests/t.rs:12:5:\nassertion `left == right` failed\ntest result: FAILED. 1 passed; 1 failed\n";
        let names = extract_test_names(text);
        assert_eq!(names, vec!["tests::bad".to_owned()]);
        assert!(looks_like_test_failure(text));
        assert!(!looks_like_test_failure("all good"));
        assert_eq!(
            extract_location(text),
            Some("crates/demo/tests/t.rs:12".to_owned())
        );
    }

    #[test]
    fn extracts_clippy_lint_and_arrow_location() {
        let text = "warning: unused import: `std::fs`\n --> crates/demo/src/lib.rs:1:5\n = note: `#[warn(clippy::too_many_lines)]`\n";
        assert_eq!(extract_codes(text), Vec::<String>::new());
        assert_eq!(
            extract_location(text),
            Some("crates/demo/src/lib.rs:1".to_owned())
        );
        assert_eq!(extract_lint_label(text), "clippy::too_many_lines");
        assert_eq!(
            extract_lint_label("error: unused variable: `x`\n --> crates/a.rs:2:3\n"),
            "error: unused variable: `x`"
        );
    }
}
