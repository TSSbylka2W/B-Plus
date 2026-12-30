pub fn is_call(op: &str) -> bool {
    op.starts_with("call") || op.starts_with("jmp")
}

pub fn parse_numeric(text: &str) -> Option<usize> {
    if let Some(hex) = text.strip_prefix("0x") {
        return usize::from_str_radix(hex, 16).ok();
    }
    text.parse::<usize>().ok()
}

pub fn sub_rsp_bytes(op: &str, rest: &str) -> usize {
    if !op.starts_with("sub") || !rest.contains("rsp") {
        return 0;
    }
    if let Some(pos) = rest.find('$') {
        let digits: String = rest
            .get(pos + 1..)
            .unwrap_or("")
            .chars()
            .take_while(|ch| ch.is_ascii_hexdigit() || *ch == 'x')
            .collect();
        return parse_numeric(&digits).unwrap_or(0);
    }
    rest.split_once(',')
        .and_then(|(_, right)| parse_numeric(right.trim()))
        .unwrap_or(0)
}

pub fn keep_entry(source: &str, entry: &str) -> String {
    let name = entry.trim();
    if name.is_empty() || name.contains('<') {
        return source.to_owned();
    }
    let call = format!("{name}(");
    let mut out = String::with_capacity(source.len().saturating_add(32));
    let mut depth = 0_i32;
    for line in source.lines() {
        let trimmed = line.trim_start();
        let is_fn = depth == 0 && trimmed.contains(&call) && trimmed.contains("fn ");
        let already_marked = out.trim_end().ends_with("#[no_mangle]");
        if is_fn && !already_marked {
            out.push_str("#[no_mangle]\n");
        }
        out.push_str(line);
        out.push('\n');
        depth += i32::try_from(line.matches('{').count()).unwrap_or(0);
        depth -= i32::try_from(line.matches('}').count()).unwrap_or(0);
    }
    out
}
