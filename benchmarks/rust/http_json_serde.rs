fn build_json(id: i64, n: i64, idx: i64) -> String {
    let mut text = String::from("{\"id\":");
    text.push_str(&id.to_string());
    text.push_str(",\"n\":");
    text.push_str(&n.to_string());
    text.push_str(",\"s\":\"item");
    text.push_str(&idx.to_string());
    text.push_str("\"}");
    text
}

fn ws(bytes: &[u8], mut at: usize) -> usize {
    while at < bytes.len() && bytes[at].is_ascii_whitespace() {
        at += 1;
    }
    at
}

fn skip_string(bytes: &[u8], mut pos: usize) -> Option<usize> {
    if pos >= bytes.len() || bytes[pos] != b'"' {
        return None;
    }
    pos += 1;
    while pos < bytes.len() {
        let b = bytes[pos];
        if b == b'\\' {
            pos += 2;
        } else if b == b'"' {
            return Some(pos + 1);
        } else {
            pos += 1;
        }
    }
    None
}

fn skip_value(bytes: &[u8], pos: usize, depth: usize) -> Option<usize> {
    if depth > 64 || pos >= bytes.len() {
        return None;
    }
    let b = bytes[pos];
    if b == b'"' {
        return skip_string(bytes, pos);
    }
    if b == b'{' || b == b'[' {
        let close = if b == b'{' { b'}' } else { b']' };
        let mut at = ws(bytes, pos + 1);
        if at < bytes.len() && bytes[at] == close {
            return Some(at + 1);
        }
        loop {
            if b == b'{' {
                at = skip_string(bytes, at)?;
                at = ws(bytes, at);
                if at >= bytes.len() || bytes[at] != b':' {
                    return None;
                }
                at = ws(bytes, at + 1);
            }
            at = skip_value(bytes, at, depth + 1)?;
            at = ws(bytes, at);
            if at >= bytes.len() {
                return None;
            }
            let sep = bytes[at];
            if sep == close {
                return Some(at + 1);
            }
            if sep != b',' {
                return None;
            }
            at = ws(bytes, at + 1);
        }
    }
    let start = pos;
    let mut at = pos;
    while at < bytes.len() {
        let c = bytes[at];
        if c == b',' || c == b'}' || c == b']' || c.is_ascii_whitespace() {
            return if at > start { Some(at) } else { None };
        }
        if c == b'"' || c == b'{' || c == b'[' || c == b':' {
            return None;
        }
        at += 1;
    }
    Some(at)
}

fn json_valid(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() > 1_000_000 {
        return false;
    }
    let start = ws(bytes, 0);
    let Some(end) = skip_value(bytes, start, 0) else {
        return false;
    };
    ws(bytes, end) == bytes.len()
}

fn find_value(text: &str, key: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let needle = format!("\"{}\"", key);
    let pattern = needle.as_bytes();
    let mut at = 0;
    while at + pattern.len() < bytes.len() {
        if &bytes[at..at + pattern.len()] == pattern {
            let mut next = at + pattern.len();
            while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                next += 1;
            }
            if next < bytes.len() && bytes[next] == b':' {
                next += 1;
                while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                    next += 1;
                }
                return Some(next);
            }
        }
        at += 1;
    }
    None
}

fn get_i64(text: &str, key: &str) -> i64 {
    let Some(start) = find_value(text, key) else {
        return 0;
    };
    let bytes = text.as_bytes();
    let mut at = start;
    let mut sign: i64 = 1;
    if at < bytes.len() && bytes[at] == b'-' {
        sign = -1;
        at += 1;
    }
    let mut value: i64 = 0;
    while at < bytes.len() && bytes[at].is_ascii_digit() {
        value = value * 10 + (bytes[at] - b'0') as i64;
        at += 1;
    }
    value * sign
}

fn get_string(text: &str, key: &str) -> String {
    let Some(start) = find_value(text, key) else {
        return String::new();
    };
    let bytes = text.as_bytes();
    if start >= bytes.len() || bytes[start] != b'"' {
        return String::new();
    }
    let mut at = start + 1;
    let mut out = String::new();
    while at < bytes.len() && bytes[at] != b'"' {
        if bytes[at] == b'\\' && at + 1 < bytes.len() {
            let next = bytes[at + 1];
            let decoded = if next == b'n' {
                b'\n'
            } else if next == b'r' {
                b'\r'
            } else if next == b't' {
                b'\t'
            } else {
                next
            };
            out.push(decoded as char);
            at += 2;
        } else {
            out.push(bytes[at] as char);
            at += 1;
        }
    }
    out
}

fn status_text(code: i64) -> &'static str {
    if code == 200 { "OK" } else { "Unknown" }
}

fn http_response(code: i64, content_type: &str, payload: &str) -> String {
    let mut text = String::from("HTTP/1.1 ");
    text.push_str(&code.to_string());
    text.push(' ');
    text.push_str(status_text(code));
    text.push_str("\r\nContent-Type: ");
    text.push_str(content_type);
    text.push_str("\r\nContent-Length: ");
    text.push_str(&payload.len().to_string());
    text.push_str("\r\nConnection: close\r\n\r\n");
    text.push_str(payload);
    text
}

fn header_end(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at + 3 < bytes.len() {
        if bytes[at] == b'\r' && bytes[at + 1] == b'\n' && bytes[at + 2] == b'\r' && bytes[at + 3] == b'\n' {
            return Some(at);
        }
        at += 1;
    }
    None
}

fn http_status_code(response: &str) -> i64 {
    let bytes = response.as_bytes();
    if bytes.len() < 12 || !bytes.starts_with(b"HTTP") {
        return 0;
    }
    let mut at = 0;
    while at + 2 < bytes.len() && bytes[at] != b' ' {
        at += 1;
    }
    let a = bytes[at + 1].wrapping_sub(b'0') as i64;
    let b = bytes[at + 2].wrapping_sub(b'0') as i64;
    let c = bytes[at + 3].wrapping_sub(b'0') as i64;
    if !(0..=9).contains(&a) || !(0..=9).contains(&b) || !(0..=9).contains(&c) {
        return 0;
    }
    a * 100 + b * 10 + c
}

fn http_header_value(response: &str, name: &str) -> String {
    let bytes = response.as_bytes();
    let end = match header_end(response) {
        Some(at) => at,
        None => bytes.len(),
    };
    let mut at = 0;
    while at < end {
        let mut line_end = at;
        while line_end < end && bytes[line_end] != b'\n' {
            line_end += 1;
        }
        if line_end > at + name.len() + 1 {
            let matches = (0..name.len()).all(|i| {
                bytes[at + i].to_ascii_lowercase() == name.as_bytes()[i].to_ascii_lowercase()
            });
            if matches && bytes[at + name.len()] == b':' {
                let mut value_start = at + name.len() + 1;
                while value_start < line_end && bytes[value_start] == b' ' {
                    value_start += 1;
                }
                let mut value_end = line_end;
                while value_end > value_start && bytes[value_end - 1] == b'\r' {
                    value_end -= 1;
                }
                return String::from_utf8_lossy(&bytes[value_start..value_end]).into_owned();
            }
        }
        at = line_end + 1;
    }
    String::new()
}

fn http_body(response: &str) -> String {
    match header_end(response) {
        Some(at) => response[at + 4..].to_string(),
        None => String::new(),
    }
}

fn main() {
    let mut acc: i64 = 0;
    let mut i: i64 = 0;
    while i < 50_000 {
        let id = i + 1000;
        let n = (i * 37 + 5) & 65_535;
        let text = build_json(id, n, i);
        let valid = json_valid(&text);
        let parsed_id = get_i64(&text, "id");
        let parsed_n = get_i64(&text, "n");
        let parsed_s = get_string(&text, "s");
        let s_len = parsed_s.len() as i64;
        let first = match parsed_s.as_bytes().first() {
            Some(byte) => *byte as i64,
            None => 0,
        };
        let response = http_response(200, "application/json", &text);
        let status = http_status_code(&response);
        let header = http_header_value(&response, "Content-Type");
        let header_len: i64 = if header == "application/json" { 16 } else { 0 };
        let body = http_body(&response);
        let body_len = body.len() as i64;
        let mut body_hash: i64 = 0;
        for byte in body.as_bytes() {
            body_hash = body_hash.wrapping_mul(131).wrapping_add(*byte as i64) & 0xffff_ffff;
        }
        let text_len = text.len() as i64;
        let flag: i64 = if valid { 1 } else { 0 };
        acc = acc
            .wrapping_mul(1_103_515_245)
            .wrapping_add(flag + parsed_id + parsed_n + s_len + first + status + header_len + body_len + body_hash + text_len + 12_345)
            & 0xffff_ffff;
        i += 1;
    }
    println!("{}", acc);
}
