use crate::scanutil::{collapse_ws, mask_line};

const MAX_SIGNATURE_CHARS: usize = 160;
const MAX_TYPE_CHARS: usize = 3000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SignatureSpan {
    pub text: String,
    pub start: usize,
    pub end: usize,
}

fn allowed_prefix(prefix: &str) -> bool {
    let mut tokens = prefix.split_whitespace();
    tokens.all(|token| {
        matches!(
            token,
            "pub"
                | "pub(crate)"
                | "pub(super)"
                | "pub(in)"
                | "async"
                | "const"
                | "unsafe"
                | "extern"
                | "pure"
                | "view"
                | "export"
                | "inline"
                | "default"
                | "sealed"
                | "\"C\""
                | "fn"
                | "struct"
                | "enum"
                | "trait"
                | "#[test]"
        ) || token.starts_with("#[")
            || token.starts_with("pub(")
    })
}

fn find_keyword(line: &str) -> Option<&'static str> {
    let masked = mask_line(line);
    let bytes = masked.as_bytes();
    for (index, _) in masked.char_indices() {
        if index > 0 {
            let prev = bytes.get(index - 1).copied().unwrap_or(b' ');
            if prev.is_ascii_alphanumeric() || prev == b'_' {
                continue;
            }
        }
        let rest = masked.get(index..)?;
        for keyword in ["fn", "struct", "enum"] {
            let Some(after) = rest.strip_prefix(keyword) else {
                continue;
            };
            let next = after.as_bytes().first().copied().unwrap_or(b' ');
            if !(next.is_ascii_alphanumeric() || next == b'_') {
                let prefix = masked.get(..index).unwrap_or("").trim();
                if allowed_prefix(prefix) {
                    return Some(keyword);
                }
            }
        }
    }
    None
}

fn attached_attributes(lines: &[&str], start: usize) -> (usize, String) {
    let mut first = start;
    while first > 0 {
        let previous = lines.get(first - 1).map_or("", |line| line.trim());
        if previous.starts_with("#[") && previous.ends_with(']') {
            first -= 1;
        } else {
            break;
        }
    }
    if first == start {
        return (start, String::new());
    }
    let mut prefix = String::new();
    for line in lines.iter().take(start).skip(first) {
        let trimmed = line.trim();
        if trimmed.starts_with("#[derive(") {
            continue;
        }
        if !prefix.is_empty() {
            prefix.push(' ');
        }
        prefix.push_str(trimmed);
    }
    (first, prefix)
}

fn brace_delta(line: &str, depth: &mut i32) -> bool {
    let mut opened = false;
    for ch in mask_line(line).chars() {
        if ch == '{' {
            *depth += 1;
            opened = true;
        } else if ch == '}' && *depth > 0 {
            *depth -= 1;
        }
    }
    opened
}

fn brace_end(lines: &[&str], start: usize) -> usize {
    let mut depth = 0_i32;
    let mut opened = false;
    for (offset, line) in lines.iter().enumerate().skip(start) {
        opened |= brace_delta(line, &mut depth);
        if opened && depth == 0 {
            return offset + 1;
        }
    }
    start + 1
}

fn collect_fn(lines: &[&str], start: usize, first: &str) -> (String, usize) {
    let mut text = first.to_owned();
    let mut cursor = start;
    while !text.contains('{')
        && !text.contains(';')
        && cursor + 1 < lines.len()
        && cursor < start + 10
    {
        cursor += 1;
        if let Some(next) = lines.get(cursor) {
            text.push(' ');
            text.push_str(next.trim());
        }
    }
    let brace = text.find('{');
    let semi = text.find(';');
    let header_end = match (brace, semi) {
        (Some(left), Some(right)) if right < left => right,
        (Some(left), _) => left,
        (None, Some(right)) => right,
        (None, None) => text.len(),
    };
    let header = text.get(..header_end).unwrap_or(&text);
    let end = if brace.is_some() && semi.is_none_or(|right| brace.is_some_and(|left| left < right))
    {
        brace_end(lines, start)
    } else {
        cursor + 1
    };
    (collapse_ws(header, MAX_SIGNATURE_CHARS), end)
}

fn collect_type(lines: &[&str], start: usize, first: &str) -> (String, usize) {
    let mut text = first.to_owned();
    let mut cursor = start;
    let mut balance = 0_i32;
    brace_delta(first, &mut balance);
    while balance > 0 && cursor + 1 < lines.len() {
        cursor += 1;
        if let Some(next) = lines.get(cursor) {
            text.push(' ');
            text.push_str(next.trim());
            brace_delta(next, &mut balance);
        }
    }
    let cut = text.find(';').map_or(text.len(), |index| {
        if text.find('{').is_none_or(|brace| index < brace) {
            index
        } else {
            text.len()
        }
    });
    let body = text.get(..cut).unwrap_or(&text);
    (collapse_ws(body, MAX_TYPE_CHARS), cursor + 1)
}

fn declaration_head(lines: &[&str], index: usize) -> Option<(usize, &'static str, String)> {
    let line = lines.get(index)?;
    let trimmed = line.trim();
    let keyword = find_keyword(line)?;
    let (first, attrs) = attached_attributes(lines, index);
    let head = if attrs.is_empty() {
        trimmed.to_owned()
    } else {
        format!("{attrs} {trimmed}")
    };
    Some((first, keyword, head))
}

pub fn extract_signature_spans(source: &str) -> Vec<SignatureSpan> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out: Vec<SignatureSpan> = Vec::new();
    let mut index = 0_usize;
    while index < lines.len() {
        if let Some((first, keyword, head)) = declaration_head(&lines, index) {
            let (text, end) = if keyword == "fn" {
                collect_fn(&lines, index, &head)
            } else {
                collect_type(&lines, index, &head)
            };
            if !text.is_empty()
                && !out
                    .iter()
                    .any(|item| item.text == text && item.start == first + 1)
            {
                out.push(SignatureSpan {
                    text,
                    start: first + 1,
                    end: end.max(first + 1),
                });
            }
        }
        index += 1;
    }
    out
}

pub fn extract_signatures(source: &str) -> Vec<String> {
    extract_signature_spans(source)
        .into_iter()
        .map(|span| span.text)
        .collect()
}
