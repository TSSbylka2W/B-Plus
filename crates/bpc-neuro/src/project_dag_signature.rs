use crate::project_dag::{FunctionNode, MAX_FUNCTION_LINES};

fn set_trimmed(target: &mut String, text: &str) {
    target.clear();
    target.push_str(text.trim());
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn leading_ident(text: &str) -> Option<(String, &str)> {
    let trimmed = text.trim_start();
    let mut chars = trimmed.char_indices();
    let (_, first) = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    let end = trimmed
        .char_indices()
        .find(|(_, ch)| !is_ident_char(*ch))
        .map_or(trimmed.len(), |(index, _)| index);
    let name = trimmed.get(..end)?;
    Some((name.to_owned(), trimmed.get(end..).unwrap_or("")))
}

fn split_top<'a>(text: &'a str, delims: &[char]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut depth = 0_i32;
    let mut start = 0_usize;
    for (index, ch) in text.char_indices() {
        match ch {
            '(' | '[' | '{' => depth = depth.saturating_add(1),
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && delims.contains(&ch) {
            if let Some(part) = text.get(start..index)
                && !part.trim().is_empty()
            {
                out.push(part);
            }
            start = index.saturating_add(ch.len_utf8());
        }
    }
    if let Some(part) = text.get(start..)
        && !part.trim().is_empty()
    {
        out.push(part);
    }
    out
}

fn matching_close(text: &str, open: usize, opener: char, closer: char) -> Option<usize> {
    let mut depth = 0_i32;
    for (index, ch) in text.char_indices() {
        if index < open {
            continue;
        }
        if ch == opener {
            depth = depth.saturating_add(1);
        } else if ch == closer {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

fn parse_params(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in split_top(text, &[',']) {
        let piece = part.trim();
        if piece.is_empty() {
            continue;
        }
        if let Some((name, ty)) = piece.split_once(':') {
            let clean = name.trim().trim_start_matches("mut ").trim();
            let ty = ty.trim();
            if !clean.is_empty() && !ty.is_empty() {
                out.push((clean.to_owned(), ty.to_owned()));
            }
        } else {
            out.push((piece.to_owned(), "i64".to_owned()));
        }
    }
    out
}

fn parse_item(segment: &str) -> Option<FunctionNode> {
    let cleaned = segment.trim();
    let lower = cleaned.to_ascii_lowercase();
    if cleaned.is_empty()
        || lower.starts_with("depends")
        || lower.starts_with("with ")
        || lower.starts_with("functions ")
    {
        return None;
    }
    let body = cleaned
        .strip_prefix("fn ")
        .or_else(|| cleaned.strip_prefix("pub fn "))
        .unwrap_or(cleaned)
        .trim();
    let (name, rest) = leading_ident(body)?;
    if matches!(name.as_str(), "module" | "depends" | "fn") {
        return None;
    }
    let mut params = Vec::new();
    let mut return_type = "i64".to_owned();
    let mut responsibility = String::new();
    let mut tail = rest.trim_start();
    if tail.starts_with('(') {
        let open = tail.find('(')?;
        let close = matching_close(tail, open, '(', ')')?;
        let inner = tail.get(open.saturating_add(1)..close).unwrap_or("");
        params = parse_params(inner);
        tail = tail
            .get(close.saturating_add(1)..)
            .unwrap_or("")
            .trim_start();
    }
    if let Some(after_arrow) = tail.strip_prefix("->") {
        let text = after_arrow.trim();
        if let Some((ret, desc)) = text.split_once(':') {
            if !ret.trim().is_empty() {
                set_trimmed(&mut return_type, ret);
            }
            set_trimmed(&mut responsibility, desc);
        } else if !text.is_empty() {
            set_trimmed(&mut return_type, text);
        }
    } else if let Some(desc) = tail.strip_prefix(':') {
        set_trimmed(&mut responsibility, desc);
    } else if !tail.is_empty() {
        set_trimmed(&mut responsibility, tail.trim_start_matches(':'));
    }
    let responsibility = if responsibility.is_empty() {
        "implement behavior".to_owned()
    } else {
        responsibility
    };
    Some(FunctionNode {
        name,
        responsibility,
        budget_lines: MAX_FUNCTION_LINES,
        params,
        return_type,
    })
}

pub fn parse_functions(text: &str) -> Vec<FunctionNode> {
    let strong = text.chars().any(|ch| matches!(ch, ';' | '\n'));
    let delims: &[char] = if strong { &[';', '\n'] } else { &[','] };
    let mut out: Vec<FunctionNode> = Vec::new();
    for raw in split_top(text, delims) {
        let pieces: Vec<&str> = if strong {
            vec![raw]
        } else {
            raw.split(" and ")
                .flat_map(|item| item.split(" и "))
                .collect()
        };
        for piece in pieces {
            let Some(node) = parse_item(piece) else {
                continue;
            };
            if out.iter().any(|item| item.name == node.name) {
                continue;
            }
            out.push(node);
        }
    }
    out
}
