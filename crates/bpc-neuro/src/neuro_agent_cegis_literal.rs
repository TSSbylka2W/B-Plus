fn hex_digit(ch: char) -> Option<u8> {
    match ch {
        '0'..='9' => Some(ch as u8 - b'0'),
        'a'..='f' => Some(ch as u8 - b'a' + 10),
        'A'..='F' => Some(ch as u8 - b'A' + 10),
        _ => None,
    }
}

pub fn parse_string(text: &str) -> Option<String> {
    let trimmed = text.trim().trim_start_matches('&').trim();
    let inner = trimmed.strip_prefix('"')?.strip_suffix('"')?;
    let mut chars = inner.chars();
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '0' => out.push('\0'),
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            'x' => {
                let high = hex_digit(chars.next()?)?;
                let low = hex_digit(chars.next()?)?;
                out.push(char::from(high.saturating_mul(16).saturating_add(low)));
            }
            other => out.push(other),
        }
    }
    Some(out)
}

fn parse_int_literal(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    if let Ok(value) = trimmed.parse::<i64>() {
        return Some(value);
    }
    let bytes = trimmed.as_bytes();
    let start = usize::from(matches!(bytes.first(), Some(b'-' | b'+')));
    let mut end = start;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end = end.saturating_add(1);
    }
    if end == start {
        return None;
    }
    let head = trimmed.get(..end)?;
    let tail = trimmed.get(end..)?;
    if tail
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        head.parse::<i64>().ok()
    } else {
        None
    }
}

fn int_list_inner(text: &str) -> Option<&str> {
    if matches!(text, "Vec::new()" | "vec![]" | "[]") {
        return Some("");
    }
    if let Some(rest) = text.strip_prefix("vec![") {
        return rest.strip_suffix(']');
    }
    let inner = text.strip_prefix('[')?.strip_suffix(']')?;
    Some(inner)
}

pub fn parse_ints(text: &str) -> Option<Vec<i64>> {
    let trimmed = text.trim().trim_start_matches('&').trim();
    let inner = int_list_inner(trimmed)?.trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for part in inner.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        out.push(parse_int_literal(part)?);
    }
    Some(out)
}
