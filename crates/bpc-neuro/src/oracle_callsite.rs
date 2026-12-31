use std::fs;
use std::path::Path;

pub fn source_line_at(rs_path: &Path, output: &str) -> Option<String> {
    let marker = ".rs:";
    let pos = output.find(marker)?;
    let tail = output.get(pos.saturating_add(marker.len())..)?;
    let digits: String = tail.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    let line_no = digits.parse::<usize>().ok()?;
    let text = fs::read_to_string(rs_path).ok()?;
    text.lines()
        .nth(line_no.saturating_sub(1))
        .map(|line| line.trim().to_owned())
}

fn matching_paren(line: &str, open: usize) -> Option<usize> {
    let mut depth = 0_i32;
    for (index, ch) in line.char_indices() {
        if index < open {
            continue;
        }
        match ch {
            '(' => depth = depth.saturating_add(1),
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn call_on_line(line: &str) -> Option<String> {
    let mut offset = 0_usize;
    while let Some(found) = line.get(offset..).and_then(|rest| rest.find('(')) {
        let open = offset.saturating_add(found);
        let head = line.get(..open).unwrap_or("");
        let start = head
            .char_indices()
            .rev()
            .take_while(|(_, ch)| {
                ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | ':')
            })
            .last()
            .map(|(index, _)| index);
        if let Some(start) = start {
            let callee = line.get(start..open).unwrap_or("");
            let macro_call = line
                .get(..start)
                .and_then(|prefix| prefix.chars().next_back())
                == Some('!');
            let keyword = matches!(
                callee,
                "if" | "while" | "for" | "match" | "return" | "move" | "fn"
            );
            if !macro_call
                && !keyword
                && callee
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
                && let Some(close) = matching_paren(line, open)
            {
                return line.get(start..=close).map(str::to_owned);
            }
        }
        offset = open.saturating_add(1);
    }
    None
}

pub fn nearby_context_call(rs_path: &Path, output: &str) -> Option<String> {
    let marker = ".rs:";
    let pos = output.find(marker)?;
    let tail = output.get(pos.saturating_add(marker.len())..)?;
    let digits: String = tail.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    let line_no = digits.parse::<usize>().ok()?;
    let text = fs::read_to_string(rs_path).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let index = line_no.saturating_sub(1);
    for step in 0..4 {
        let Some(candidate) = index.checked_sub(step).and_then(|at| lines.get(at)) else {
            break;
        };
        if let Some(call) = call_on_line(candidate) {
            return Some(call.chars().take(200).collect());
        }
    }
    None
}

pub fn assertion_call(line: &str) -> Option<String> {
    let start = line.find("assert_eq!(").or_else(|| line.find("assert!("))?;
    let marker_len = if line
        .get(start..)
        .is_some_and(|rest| rest.starts_with("assert_eq!("))
    {
        "assert_eq!("
    } else {
        "assert!("
    };
    let tail = line.get(start.saturating_add(marker_len.len())..)?;
    let mut depth = 0_i32;
    let mut end = tail.len();
    for (index, ch) in tail.char_indices() {
        if depth == 0 && matches!(ch, ')' | ']' | '}' | ',') {
            end = index;
            break;
        }
        match ch {
            '(' | '[' | '{' => depth = depth.saturating_add(1),
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    let first = tail.get(..end)?.trim();
    (!first.is_empty()).then(|| first.chars().take(200).collect())
}

#[cfg(test)]
mod tests {
    use super::nearby_context_call;
    use std::fs;

    #[test]
    fn finds_method_call_above_failing_assertion() {
        let path = std::env::temp_dir().join(format!("bpc-callsite-{}.rs", std::process::id()));
        let source = "#[test]\nfn parser_stress() {\n    let (slice, consumed) = crate::parse_packet(&packet).unwrap();\n    assert_eq!(slice, payload);\n}\n";
        let _ = fs::write(&path, source);
        let output = format!("panicked at {}:4:5:\n assertion failed", path.display());
        let call = nearby_context_call(&path, &output);
        assert_eq!(call.as_deref(), Some("crate::parse_packet(&packet)"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn keeps_method_receiver_in_context_call() {
        let path = std::env::temp_dir().join(format!("bpc-callsite2-{}.rs", std::process::id()));
        let source = "fn t() {\n    let ok = ring.push(99);\n    assert!(ok);\n}\n";
        let _ = fs::write(&path, source);
        let output = format!("panicked at {}:3:5:", path.display());
        let call = nearby_context_call(&path, &output);
        assert_eq!(call.as_deref(), Some("ring.push(99)"));
        let _ = fs::remove_file(&path);
    }
}
