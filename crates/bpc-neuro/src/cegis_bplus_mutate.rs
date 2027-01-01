const MAX_NEIGHBORS: usize = 24;
const OP_PAIRS: [(&str, &str); 12] = [
    ("<=", "<"),
    (">=", ">"),
    ("==", "!="),
    ("&&", "||"),
    ("||", "&&"),
    ("<", "<="),
    (">", ">="),
    ("+", "-"),
    ("-", "+"),
    ("*", "+"),
    ("/", "%"),
    ("%", "/"),
];

fn push_unique(out: &mut Vec<String>, candidate: String, source: &str) {
    let fresh = candidate != source && !out.iter().any(|item| item == &candidate);
    if fresh && out.len() < MAX_NEIGHBORS {
        out.push(candidate);
    }
}

pub fn numeric_neighbors(source: &str, out: &mut Vec<String>) {
    let bytes = source.as_bytes();
    let mut index = 0_usize;
    let mut in_string = false;
    while index < bytes.len() && out.len() < MAX_NEIGHBORS {
        let byte = bytes[index];
        if byte == b'"' {
            in_string = !in_string;
            index = index.saturating_add(1);
            continue;
        }
        if in_string {
            index = index.saturating_add(1);
            continue;
        }
        let prev = index
            .checked_sub(1)
            .and_then(|slot| bytes.get(slot))
            .copied();
        let prev_ident = prev.is_some_and(|item| item.is_ascii_alphanumeric() || item == b'_');
        if byte.is_ascii_digit() && !prev_ident {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index = index.saturating_add(1);
            }
            let tail_ident = bytes
                .get(index)
                .is_some_and(|item| item.is_ascii_alphabetic() || *item == b'_');
            if tail_ident {
                continue;
            }
            let parsed = source
                .get(start..index)
                .and_then(|text| text.parse::<i64>().ok());
            if let Some(value) = parsed {
                for delta in [1_i64, -1_i64] {
                    let Some(next) = value.checked_add(delta) else {
                        continue;
                    };
                    if next < 0 {
                        continue;
                    }
                    let mut candidate = String::with_capacity(source.len().saturating_add(4));
                    candidate.push_str(source.get(..start).unwrap_or(""));
                    candidate.push_str(&next.to_string());
                    candidate.push_str(source.get(index..).unwrap_or(""));
                    push_unique(out, candidate, source);
                }
            }
            continue;
        }
        index = index.saturating_add(1);
    }
}

fn skip_operator(source: &str, at: usize, from: &str) -> bool {
    let tail = source.get(at.saturating_add(from.len())..).unwrap_or("");
    match from {
        "<" => tail.starts_with('=') || tail.starts_with('<'),
        ">" => {
            tail.starts_with('=')
                || tail.starts_with('>')
                || source.get(..at).unwrap_or("").ends_with('-')
        }
        "==" => {
            let head = source.get(..at).unwrap_or("");
            head.ends_with('!') || head.ends_with('=')
        }
        "+" => tail.starts_with('=') || tail.starts_with('+'),
        "-" => tail.starts_with('>') || tail.starts_with('=') || tail.starts_with('-'),
        "/" | "%" | "&&" | "||" => tail.starts_with('='),
        "*" => tail.starts_with('*') || tail.starts_with('='),
        _ => false,
    }
}

pub fn operator_neighbors(source: &str, out: &mut Vec<String>) {
    for (from, to) in OP_PAIRS {
        let mut offset = 0_usize;
        while out.len() < MAX_NEIGHBORS {
            let found = source.get(offset..).and_then(|rest| rest.find(from));
            let Some(found) = found else {
                break;
            };
            let at = offset.saturating_add(found);
            offset = at.saturating_add(from.len());
            if skip_operator(source, at, from) {
                continue;
            }
            let mut candidate = String::with_capacity(source.len().saturating_add(2));
            candidate.push_str(source.get(..at).unwrap_or(""));
            candidate.push_str(to);
            candidate.push_str(source.get(at.saturating_add(from.len())..).unwrap_or(""));
            push_unique(out, candidate, source);
        }
    }
}

fn splice_body(source: &str, body: &str) -> Option<String> {
    let open = source.find('{')?;
    let close = source.rfind('}')?;
    if close <= open {
        return None;
    }
    let mut out = String::with_capacity(source.len().saturating_add(body.len()));
    out.push_str(source.get(..=open).unwrap_or(""));
    out.push('\n');
    out.push_str(body);
    out.push_str(source.get(close..).unwrap_or(""));
    Some(out)
}

pub fn bplus_fallback_neighbors(source: &str, names: &[String], out: &mut Vec<String>) {
    let mut bodies: Vec<String> = vec![
        "    return 0\n".to_owned(),
        "    return 1\n".to_owned(),
        "    return -1\n".to_owned(),
    ];
    if let Some(first) = names.first() {
        bodies.push(format!("    return {first}\n"));
        bodies.push(format!(
            "    if {first} < 0 {{\n        return -1\n    }}\n    return {first}\n"
        ));
        bodies.push(format!(
            "    if {first} > 0 {{\n        return 1\n    }}\n    return 0\n"
        ));
        if let Some(second) = names.get(1) {
            bodies.push(format!("    return {first} + {second}\n"));
            bodies.push(format!("    return {first} - {second}\n"));
        }
    }
    for body in bodies {
        if out.len() >= MAX_NEIGHBORS {
            break;
        }
        if let Some(candidate) = splice_body(source, &body) {
            push_unique(out, candidate, source);
        }
    }
}

pub fn rust_fallback_neighbors(source: &str, names: &[String], out: &mut Vec<String>) {
    let mut bodies: Vec<String> = vec![
        "    return 0;\n".to_owned(),
        "    return 1;\n".to_owned(),
        "    return -1;\n".to_owned(),
    ];
    if let Some(first) = names.first() {
        bodies.push(format!("    return {first};\n"));
        bodies.push(format!(
            "    if {first} > 0 {{\n        return 1;\n    }}\n    return 0;\n"
        ));
        bodies.push(format!(
            "    if {first} < 0 {{\n        return -1;\n    }}\n    return {first};\n"
        ));
    }
    for body in bodies {
        if out.len() >= MAX_NEIGHBORS {
            break;
        }
        if let Some(candidate) = splice_body(source, &body) {
            push_unique(out, candidate, source);
        }
    }
}

pub fn rust_slice_guards(source: &str, slices: &[String], out: &mut Vec<String>) {
    let Some(open) = source.find('{') else {
        return;
    };
    let head = source.get(..=open).unwrap_or("");
    let rest = source.get(open.saturating_add(1)..).unwrap_or("");
    for name in slices {
        if out.len() >= MAX_NEIGHBORS {
            break;
        }
        let guard = format!("\n    if {name}.is_empty() {{\n        return 0;\n    }}");
        let candidate = format!("{head}{guard}{rest}");
        push_unique(out, candidate, source);
    }
}
