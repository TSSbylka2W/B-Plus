const MAX_REFINE_VARIANTS: usize = 12;

fn parse_after(text: &str, marker: &str) -> Option<i64> {
    let start = text.find(marker)?.saturating_add(marker.len());
    let tail = text.get(start..)?.trim_start();
    let mut end = 0_usize;
    for (index, ch) in tail.char_indices() {
        if (index == 0 && ch == '-') || ch.is_ascii_digit() {
            end = index.saturating_add(ch.len_utf8());
        } else {
            break;
        }
    }
    let digits = tail.get(..end)?;
    if digits.is_empty() || digits == "-" {
        return None;
    }
    digits.parse::<i64>().ok()
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn replace_number_once(source: &str, from: i64, to: i64) -> Option<String> {
    if from == to {
        return None;
    }
    let needle = from.to_string();
    let replacement = to.to_string();
    let bytes = source.as_bytes();
    let needle_bytes = needle.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut index = 0_usize;
    let mut replaced = false;
    while index < bytes.len() {
        let end = index.saturating_add(needle_bytes.len());
        if end <= bytes.len()
            && bytes.get(index..end) == Some(needle_bytes)
            && (index == 0 || !is_ident_byte(bytes[index - 1]))
            && (end == bytes.len() || !is_ident_byte(bytes[end]))
        {
            out.push_str(&replacement);
            index = end;
            replaced = true;
            continue;
        }
        out.push(char::from(bytes[index]));
        index = index.saturating_add(1);
    }
    replaced.then_some(out)
}

fn push_unique(out: &mut Vec<String>, candidate: String) {
    if out.len() >= MAX_REFINE_VARIANTS || candidate.trim().is_empty() {
        return;
    }
    if !out.iter().any(|item| item == &candidate) {
        out.push(candidate);
    }
}

fn comparison_mutants(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut index = 0_usize;
    while index < bytes.len() && out.len() < 4 {
        let rest = bytes.get(index..).unwrap_or(&[]);
        let (new, width) = if rest.starts_with(b"<=") {
            ("<", 2_usize)
        } else if rest.starts_with(b">=") {
            (">", 2_usize)
        } else if rest.starts_with(b"<") && !rest.starts_with(b"<<") {
            ("<=", 1_usize)
        } else if rest.starts_with(b">")
            && !rest.starts_with(b">>")
            && index > 0
            && bytes[index - 1] != b'-'
        {
            (">=", 1_usize)
        } else {
            index = index.saturating_add(1);
            continue;
        };
        let mut candidate = String::with_capacity(source.len().saturating_add(2));
        candidate.push_str(source.get(..index).unwrap_or(""));
        candidate.push_str(new);
        candidate.push_str(source.get(index.saturating_add(width)..).unwrap_or(""));
        push_unique(&mut out, candidate);
        index = index.saturating_add(width);
    }
    out
}

fn assertion_mutants(source: &str, feedback: &str) -> Vec<String> {
    let mut out = Vec::new();
    let left = parse_after(feedback, "left:");
    let right = parse_after(feedback, "right:");
    if let (Some(actual), Some(expected)) = (left, right) {
        for from in [expected, actual] {
            for delta in [1_i64, -1_i64] {
                if let Some(value) = from.checked_add(delta)
                    && let Some(candidate) = replace_number_once(source, from, value)
                {
                    push_unique(&mut out, candidate);
                }
            }
        }
        if let Some(candidate) = replace_number_once(source, expected, actual) {
            push_unique(&mut out, candidate);
        }
    }
    out
}

fn is_test_feedback(feedback: &str) -> bool {
    feedback.contains("E-ORACLE-TEST")
        || feedback.contains("tests failed")
        || feedback.contains("assertion")
        || feedback.contains("failed=")
        || feedback.contains("bplus test")
}

pub fn refine_candidates(previous: &str, feedback: &str) -> Vec<String> {
    if previous.trim().is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    push_unique(&mut out, previous.to_owned());
    if !is_test_feedback(feedback) {
        return out;
    }
    for candidate in assertion_mutants(previous, feedback) {
        push_unique(&mut out, candidate);
    }
    for candidate in comparison_mutants(previous) {
        push_unique(&mut out, candidate);
    }
    out
}

pub fn feedback_context(diagnostics: &str, previous_code: &str) -> String {
    let code: String = previous_code.chars().take(900).collect();
    let mut text = String::with_capacity(
        diagnostics
            .len()
            .saturating_add(code.len())
            .saturating_add(32),
    );
    text.push_str(diagnostics);
    if !code.trim().is_empty() {
        text.push_str("\nprevious_code:\n");
        text.push_str(&code);
    }
    text.chars().take(2048).collect()
}

#[cfg(test)]
mod tests {
    use super::{feedback_context, refine_candidates};

    #[test]
    fn refines_assertion_literals_and_comparisons() {
        let source = "fn pick(value: i64) -> i64 {\n    if value < 4 {\n        return 4\n    }\n    return 0\n}\n";
        let feedback =
            "E-ORACLE-TEST: rust tests failed: 0/1 passed; assertion failed left: 5 right: 4";
        let variants = refine_candidates(source, feedback);
        assert!(variants.len() > 1);
        assert!(variants.iter().any(|item| item.contains("return 5")));
        assert!(variants.iter().any(|item| item.contains("value <= 4")));
    }

    #[test]
    fn feedback_context_carries_previous_code() {
        let text = feedback_context("failed oracle_b", "fn f() -> i64 { 1 }");
        assert!(text.contains("failed oracle_b"));
        assert!(text.contains("previous_code"));
        assert!(text.contains("fn f()"));
    }
}
