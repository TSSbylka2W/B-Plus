#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RustTestSummary {
    pub passed: usize,
    pub failed: usize,
    pub failed_names: Vec<String>,
    pub detail: String,
}

fn parse_count(tokens: &[&str], index: usize) -> Option<usize> {
    let raw = *tokens.get(index)?;
    let label = *tokens.get(index.saturating_add(1)).unwrap_or(&"");
    if !label.starts_with("passed") && !label.starts_with("failed") {
        return None;
    }
    raw.trim_matches(|ch: char| !ch.is_ascii_digit())
        .parse::<usize>()
        .ok()
}

fn parse_result_line(line: &str) -> Option<(usize, usize)> {
    let mut passed = None;
    let mut failed = None;
    let tokens: Vec<&str> = line.split_whitespace().collect();
    for index in 0..tokens.len() {
        let label = *tokens.get(index).unwrap_or(&"");
        if label.starts_with("passed") && passed.is_none() {
            passed = parse_count(&tokens, index.saturating_sub(1));
        }
        if label.starts_with("failed") && failed.is_none() {
            failed = parse_count(&tokens, index.saturating_sub(1));
        }
    }
    Some((passed?, failed?))
}

fn failed_name(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("test ")?;
    let (name, outcome) = rest.split_once(" ... ")?;
    if !outcome.trim().starts_with("FAILED") {
        return None;
    }
    let clean = name.trim();
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_owned())
    }
}

fn detail_line(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.contains("panicked at")
        || trimmed.starts_with("assertion")
        || trimmed.starts_with("left:")
        || trimmed.starts_with("right:")
        || trimmed.starts_with("expected")
        || trimmed.starts_with("found")
        || trimmed.contains("bpc_call=")
        || trimmed.contains("zero-alloc violated")
}

fn truncate_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn compact_join(parts: &[String], limit: usize) -> String {
    let joined = parts.join(" | ");
    truncate_chars(
        &joined.split_whitespace().collect::<Vec<&str>>().join(" "),
        limit,
    )
}

pub fn parse_rust_test_output(stdout: &str, stderr: &str) -> RustTestSummary {
    let combined = format!("{stdout}\n{stderr}");
    let mut summary = RustTestSummary::default();
    let mut detail_parts: Vec<String> = Vec::new();
    let mut in_detail = false;
    for line in combined.lines() {
        if line.trim_start().starts_with("test result:")
            && let Some((passed, failed)) = parse_result_line(line)
        {
            summary.passed = summary.passed.max(passed);
            summary.failed = summary.failed.max(failed);
        }
        if let Some(name) = failed_name(line)
            && !summary.failed_names.iter().any(|item| item == &name)
        {
            summary.failed_names.push(name);
        }
        if line.contains("panicked at") {
            in_detail = true;
        }
        if in_detail && detail_line(line) && detail_parts.len() < 8 {
            detail_parts.push(truncate_chars(line.trim(), 220));
        }
        if line.trim_start().starts_with("failures:") && !detail_parts.is_empty() {
            in_detail = false;
        }
    }
    if detail_parts.is_empty() {
        for line in combined.lines() {
            let trimmed = line.trim();
            if trimmed.contains("FAILED") || trimmed.contains("failed") {
                detail_parts.push(truncate_chars(trimmed, 90));
                break;
            }
        }
    }
    summary.detail = compact_join(&detail_parts, 360);
    summary
}

pub fn rust_failure_message(summary: &RustTestSummary) -> String {
    let total = summary.passed.saturating_add(summary.failed).max(1);
    let names = if summary.failed_names.is_empty() {
        String::new()
    } else {
        format!("; failed={}", summary.failed_names.join(","))
    };
    let detail = if summary.detail.is_empty() {
        String::new()
    } else {
        format!("; {}", summary.detail)
    };
    truncate_chars(
        &format!(
            "rust tests failed: {}/{} passed{names}{detail}",
            summary.passed, total
        ),
        520,
    )
}

pub fn rust_progress(summary: &RustTestSummary) -> i32 {
    let passed = u32::try_from(summary.passed).unwrap_or(u32::MAX);
    let total =
        u32::try_from(summary.passed.saturating_add(summary.failed).max(1)).unwrap_or(u32::MAX);
    crate::verify_progress::partial_progress_milli(true, passed, total, false)
}

#[cfg(test)]
mod tests {
    use super::{parse_rust_test_output, rust_failure_message, rust_progress};

    #[test]
    fn parses_failed_test_name_counts_and_assertion_detail() {
        let stdout = "running 3 tests\ntest oracle_a ... ok\ntest oracle_b ... FAILED\ntest oracle_c ... ok\n\nfailures:\n\n---- oracle_b stdout ----\nthread 'oracle_b' panicked at src/lib.rs:42:9:\nassertion `left == right` failed\n  left: 5\n right: 4\n\nfailures:\n    oracle_b\n\ntest result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n";
        let summary = parse_rust_test_output(stdout, "");
        assert_eq!(summary.passed, 2);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.failed_names, vec!["oracle_b".to_owned()]);
        let message = rust_failure_message(&summary);
        assert!(message.contains("2/3 passed"), "{message}");
        assert!(message.contains("oracle_b"), "{message}");
        assert!(message.contains("left: 5"), "{message}");
        assert!(message.contains("right: 4"), "{message}");
        assert!(rust_progress(&summary) > 500);
        assert!(rust_progress(&summary) < 1000);
    }

    #[test]
    fn keeps_counterexample_call_and_expected_value_in_feedback() {
        let long_path = "C:\\Users\\Local\\AppData\\Local\\Temp\\bpc-sandbox-1234\\bpc-neuro-oracle\\rust_1234_77.rs:42:9";
        let stdout = format!(
            "running 1 test\ntest oracle_boundary_0 ... FAILED\n\nfailures:\n\n---- oracle_boundary_0 stdout ----\nthread 'oracle_boundary_0' panicked at {long_path}:\nassertion `left == right` failed: bpc_call=mix(7, 2)\n  left: 9\n right: 14\n\nfailures:\n    oracle_boundary_0\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n"
        );
        let summary = parse_rust_test_output(&stdout, "");
        let message = rust_failure_message(&summary);
        assert!(message.contains("bpc_call=mix(7, 2)"), "{message}");
        assert!(message.contains("right: 14"), "{message}");
    }
}
