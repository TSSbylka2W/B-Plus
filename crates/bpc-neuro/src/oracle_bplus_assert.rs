fn matching_close(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, ch) in text.char_indices() {
        match ch {
            '(' => depth = depth.saturating_add(1),
            ')' => {
                if depth == 0 {
                    return Some(index);
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    None
}

fn top_level_comparison(expr: &str) -> Option<(&str, &str)> {
    let bytes = expr.as_bytes();
    let mut depth = 0_usize;
    let mut index = 0_usize;
    while index < bytes.len() {
        let ch = bytes[index];
        if ch == b'(' || ch == b'[' || ch == b'{' {
            depth = depth.saturating_add(1);
            index = index.saturating_add(1);
            continue;
        }
        if ch == b')' || ch == b']' || ch == b'}' {
            depth = depth.saturating_sub(1);
            index = index.saturating_add(1);
            continue;
        }
        if depth > 0 {
            index = index.saturating_add(1);
            continue;
        }
        let width = if expr
            .get(index..)
            .is_some_and(|rest| rest.starts_with("==") || rest.starts_with("!="))
        {
            2_usize
        } else if expr
            .get(index..)
            .is_some_and(|rest| rest.starts_with("<=") || rest.starts_with(">="))
        {
            2_usize
        } else if ch == b'<' || ch == b'>' {
            1_usize
        } else {
            0_usize
        };
        if width == 0 {
            index = index.saturating_add(1);
            continue;
        }
        if width == 1 {
            let doubled = expr.get(index..).is_some_and(|rest| {
                rest.starts_with("<<") || rest.starts_with(">>")
            });
            if doubled || (ch == b'>' && index > 0 && bytes[index - 1] == b'-') {
                index = index.saturating_add(1);
                continue;
            }
        }
        let left = expr.get(..index)?.trim();
        let right = expr.get(index.saturating_add(width)..)?.trim();
        if left.is_empty() || right.is_empty() {
            return None;
        }
        return Some((left, right));
    }
    None
}

fn printable_operand(operand: &str) -> bool {
    !operand.contains("&&")
        && !operand.contains("||")
        && !operand.contains("true")
        && !operand.contains("false")
        && !operand.contains('?')
}

fn instrument_line(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let after = trimmed.strip_prefix("assert(")?;
    let close = matching_close(after)?;
    let inner = after.get(..close)?;
    let tail = after.get(close.saturating_add(1)..).unwrap_or("").trim();
    if !tail.trim_end_matches(';').trim().is_empty() {
        return None;
    }
    let (left, right) = top_level_comparison(inner)?;
    if !printable_operand(left) || !printable_operand(right) {
        return None;
    }
    let indent = line.get(..line.len().saturating_sub(trimmed.len()))?;
    Some(format!(
        "{indent}print_i64({left})\n{indent}print_i64({right})\n"
    ))
}

pub fn instrument_assertions(tests: &str) -> Option<String> {
    let mut out = String::with_capacity(tests.len().saturating_add(64));
    let mut changed = false;
    for line in tests.lines() {
        if let Some(prefix) = instrument_line(line) {
            out.push_str(&prefix);
            changed = true;
        }
        out.push_str(line);
        out.push('\n');
    }
    changed.then_some(out)
}

pub fn last_i64_pair(stdout: &[u8]) -> Option<(i64, i64)> {
    let text = String::from_utf8_lossy(stdout);
    let values: Vec<i64> = text
        .split_whitespace()
        .filter_map(|item| item.parse::<i64>().ok())
        .collect();
    let left = *values.get(values.len().checked_sub(2)?)?;
    let right = *values.last()?;
    Some((left, right))
}

#[cfg(test)]
mod tests {
    use super::{instrument_assertions, last_i64_pair};

    #[test]
    fn instruments_equality_assertions_with_operand_prints() {
        let source = "test \"t\" {\n    assert(first == second)\n    assert(actual >= 0 && actual <= limit)\n}\n";
        let Some(instrumented) = instrument_assertions(source) else {
            return;
        };
        assert!(instrumented.contains("print_i64(first)\n    print_i64(second)"));
        assert!(!instrumented.contains("print_i64(actual)"));
        assert_eq!(last_i64_pair(b"4\n5\n"), Some((4, 5)));
    }
}
