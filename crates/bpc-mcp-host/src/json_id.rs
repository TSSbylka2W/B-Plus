pub fn extract_id(line: &str) -> Option<String> {
    let bytes = line.as_bytes();
    let mut index = 0_usize;
    let mut depth = 0_i32;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                let end = skip_string(bytes, index)?;
                if depth == 1 && &line[index + 1..end - 1] == "id" {
                    let mut cursor = end;
                    skip_ws(bytes, &mut cursor);
                    if bytes.get(cursor) == Some(&b':') {
                        cursor += 1;
                        skip_ws(bytes, &mut cursor);
                        return capture_value(line, bytes, cursor);
                    }
                }
                index = end;
            }
            b'{' | b'[' => {
                depth += 1;
                index += 1;
            }
            b'}' | b']' => {
                depth -= 1;
                index += 1;
            }
            _ => index += 1,
        }
    }
    None
}

fn skip_string(bytes: &[u8], start: usize) -> Option<usize> {
    let mut index = start.saturating_add(1);
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index = index.saturating_add(2),
            b'"' => return Some(index.saturating_add(1)),
            _ => index += 1,
        }
    }
    None
}

fn skip_ws(bytes: &[u8], cursor: &mut usize) {
    while matches!(bytes.get(*cursor), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        *cursor += 1;
    }
}

fn capture_value(line: &str, bytes: &[u8], start: usize) -> Option<String> {
    if start >= bytes.len() {
        return None;
    }
    if bytes[start] == b'"' {
        let end = skip_string(bytes, start)?;
        return Some(line[start..end].to_owned());
    }
    let mut end = start;
    while end < bytes.len()
        && !matches!(
            bytes[end],
            b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n'
        )
    {
        end += 1;
    }
    (end > start).then(|| line[start..end].to_owned())
}

pub fn escape_json(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{escape_json, extract_id};

    #[test]
    fn extracts_top_level_ids_only() {
        assert_eq!(
            extract_id(r#"{"jsonrpc":"2.0","id":7,"method":"x"}"#),
            Some("7".to_owned())
        );
        assert_eq!(
            extract_id(r#"{"id":"abc","params":{"id":42}}"#),
            Some("\"abc\"".to_owned())
        );
        assert_eq!(
            extract_id(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            None
        );
        assert_eq!(
            extract_id(r#"{"params":{"id":5},"id":9}"#),
            Some("9".to_owned())
        );
    }

    #[test]
    fn escapes_error_messages() {
        assert_eq!(escape_json("a\"b\nc"), "a\\\"b\\nc");
    }
}
