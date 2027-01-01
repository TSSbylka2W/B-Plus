use crate::verify_pool_types::VerifyDiagnostic;

const CAST_TARGETS: [&str; 10] = [
    "usize", "u64", "i64", "u32", "i32", "u16", "i16", "u8", "i8", "isize",
];

fn cast_target(message: &str) -> Option<&'static str> {
    CAST_TARGETS
        .into_iter()
        .find(|target| message.contains(&format!("expected `{target}`")))
}

fn expected_type(message: &str) -> Option<&str> {
    let start = message.find("expected `")?.saturating_add(10);
    let rest = message.get(start..)?;
    let end = rest.find('`')?;
    rest.get(..end)
}

fn split_types(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut round = 0_i32;
    let mut square = 0_i32;
    let mut angle = 0_i32;
    let mut start = 0_usize;
    for (index, ch) in text.char_indices() {
        match ch {
            '(' => round += 1,
            ')' => round -= 1,
            '[' => square += 1,
            ']' => square -= 1,
            '<' => angle += 1,
            '>' if angle > 0 => angle -= 1,
            ',' if round == 0 && square == 0 && angle == 0 => {
                if let Some(part) = text.get(start..index) {
                    out.push(part.trim());
                }
                start = index.saturating_add(1);
            }
            _ => {}
        }
    }
    if let Some(part) = text.get(start..) {
        out.push(part.trim());
    }
    out
}

fn first_generic_arg(text: &str) -> Option<&str> {
    split_types(text).into_iter().next()
}

fn slice_key(ty: &str) -> Option<String> {
    let trimmed = ty.trim();
    if trimmed.contains("str") && !trimmed.contains('[') {
        return Some("str".to_owned());
    }
    let open = trimmed.find('[')?;
    let close = trimmed.rfind(']')?;
    if close <= open {
        return None;
    }
    let inner = trimmed.get(open..=close)?;
    trimmed.starts_with('&').then(|| inner.to_owned())
}

fn tuple_default(ty: &str) -> String {
    let trimmed = ty.trim();
    if trimmed == "bool" {
        return "false".to_owned();
    }
    if trimmed.starts_with("Option<") {
        return "None".to_owned();
    }
    "0".to_owned()
}

fn tuple_expr(source: &str, inner: &str) -> Option<String> {
    let trimmed = inner.trim();
    let body = trimmed.strip_prefix('(')?.strip_suffix(')')?;
    let parts = split_types(body);
    if parts.len() < 2 {
        return None;
    }
    let contract = crate::decoder_guard::parse_contract(source);
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        if let Some(key) = slice_key(part) {
            let found = contract
                .params
                .iter()
                .find(|(_, ty)| slice_key(ty).as_deref() == Some(key.as_str()))
                .map(|(name, _)| name.clone())?;
            out.push(found);
        } else {
            out.push(tuple_default(part));
        }
    }
    Some(format!("({})", out.join(", ")))
}

fn wrap_expected(source: &str, item: &VerifyDiagnostic, snippet: &str) -> Option<String> {
    let expected = expected_type(&item.message)?;
    let (wrapper, inner) = if let Some(rest) = expected.strip_prefix("Option<") {
        ("Some", rest.strip_suffix('>')?)
    } else {
        let rest = expected.strip_prefix("Result<")?;
        ("Ok", first_generic_arg(rest.strip_suffix('>')?)?)
    };
    if let Some(tuple) = tuple_expr(source, inner) {
        return Some(format!("{wrapper}({tuple})"));
    }
    Some(format!("{wrapper}({snippet})"))
}

pub fn wrap_option(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    if item.code != "E0308" {
        return None;
    }
    if !item.message.contains("expected `Option<") && !item.message.contains("expected `Result<") {
        return None;
    }
    let start = usize::try_from(item.start).unwrap_or(0).min(source.len());
    let end = usize::try_from(item.end).unwrap_or(start).min(source.len());
    if end <= start {
        return None;
    }
    let snippet = source.get(start..end)?;
    let trimmed = snippet.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("Some(")
        || trimmed.starts_with("None")
        || trimmed.starts_with("Ok(")
        || trimmed.starts_with("Err(")
    {
        return None;
    }
    let replacement = wrap_expected(source, item, snippet)?;
    let mut out = String::with_capacity(source.len().saturating_add(replacement.len()));
    out.push_str(source.get(..start)?);
    out.push_str(&replacement);
    out.push_str(source.get(end..)?);
    Some(out)
}

fn inside_function_body(source: &str, offset: usize) -> bool {
    let Some(head) = source.get(..offset.min(source.len())) else {
        return false;
    };
    let Some(fn_pos) = head.rfind("fn ") else {
        return false;
    };
    let Some(open) = source
        .get(fn_pos..)
        .and_then(|tail| tail.find('{'))
        .map(|pos| pos.saturating_add(fn_pos))
    else {
        return false;
    };
    offset > open
}

pub fn fix_cast(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    if item.code != "E0308" {
        return None;
    }
    let start = usize::try_from(item.start).unwrap_or(0).min(source.len());
    let end = usize::try_from(item.end).unwrap_or(start).min(source.len());
    if end <= start || !inside_function_body(source, start) {
        return None;
    }
    if let Some(wrapped) = wrap_option(source, item) {
        return Some(wrapped);
    }
    let target = cast_target(&item.message)?;
    let snippet = source.get(start..end)?;
    if snippet.trim().is_empty() || snippet.contains(" as ") || snippet.contains("try_from") {
        return None;
    }
    let reference_found = item.message.contains("found `&mut [")
        || item.message.contains("found `&[")
        || item.message.contains("found `&str")
        || item.message.contains("found `String");
    let replacement = if reference_found {
        if target == "usize" {
            format!("({snippet}).len()")
        } else {
            format!("({snippet}).len() as {target}")
        }
    } else if target == "usize" {
        format!("usize::try_from({snippet}).unwrap_or_default()")
    } else {
        format!("({snippet}) as {target}")
    };
    let mut out = String::with_capacity(source.len().saturating_add(replacement.len()));
    out.push_str(source.get(..start)?);
    out.push_str(&replacement);
    out.push_str(source.get(end..)?);
    Some(out)
}

fn trailing_ident(text: &str) -> Option<String> {
    let trimmed = text.trim_end();
    let start = trimmed
        .char_indices()
        .rev()
        .take_while(|(_, ch)| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | ':'))
        .last()
        .map(|(index, _)| index)?;
    let name = trimmed.get(start..)?;
    name.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
        .then(|| name.to_owned())
}

pub fn fix_slice_compare(source: &str, item: &VerifyDiagnostic) -> Option<String> {
    if item.code != "E0277"
        || !item.message.contains("can't compare")
        || !item.message.contains("integer")
        || !(item.message.contains("&[") || item.message.contains("&str"))
    {
        return None;
    }
    let start = usize::try_from(item.start).unwrap_or(0).min(source.len());
    let end = usize::try_from(item.end).unwrap_or(start).min(source.len());
    let line_start = source
        .as_bytes()
        .get(..start)
        .and_then(|bytes| bytes.iter().rposition(|byte| *byte == b'\n'))
        .map_or(0, |index| index.saturating_add(1));
    let line_end = source
        .get(start..)
        .and_then(|tail| tail.find('\n'))
        .map_or(source.len(), |delta| start.saturating_add(delta));
    let line = source.get(line_start..line_end)?;
    let relative = start.saturating_sub(line_start);
    let op = line.get(relative..relative.saturating_add(end.saturating_sub(start)))?;
    if !matches!(op.trim(), "==" | "!=" | "<" | "<=" | ">" | ">=") {
        return None;
    }
    let before = line.get(..relative)?;
    let after = line.get(relative.saturating_add(op.len())..)?;
    let lhs = trailing_ident(before)?;
    let lhs_start = relative.saturating_sub(lhs.len());
    let rhs_trimmed = after.trim_start();
    let rhs = rhs_trimmed
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .next()
        .unwrap_or("");
    if rhs.is_empty() {
        return None;
    }
    let rhs_start = relative
        .saturating_add(op.len())
        .saturating_add(after.len().saturating_sub(rhs_trimmed.len()));
    let rhs_end = rhs_start.saturating_add(rhs.len());
    let rewritten = if (op.trim() == "==" || op.trim() == "!=") && rhs == "0" {
        let negate = if op.trim() == "!=" { "!" } else { "" };
        format!("{negate}{lhs}.is_empty()")
    } else {
        format!("{lhs}.len() {} {rhs}", op.trim())
    };
    let mut out = String::with_capacity(line.len().saturating_add(rewritten.len()));
    out.push_str(line.get(..lhs_start)?);
    out.push_str(&rewritten);
    out.push_str(line.get(rhs_end..)?);
    let mut whole = String::with_capacity(source.len().saturating_add(rewritten.len()));
    whole.push_str(source.get(..line_start)?);
    whole.push_str(&out);
    whole.push_str(source.get(line_end..)?);
    Some(whole)
}
