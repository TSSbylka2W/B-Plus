use super::super::{Beam, DecodeContext};

const CONTRACT_PENALTY: i64 = 600;
const SLICE_NAMES: [&str; 4] = ["buf", "out", "edges", "offsets"];
const ARITHMETIC_OPS: [&str; 6] = ["+", "-", "*", "/", "&", "|"];

fn return_void(return_type: &str) -> bool {
    let trimmed = return_type.trim();
    trimmed.is_empty() || trimmed == "()" || trimmed == "void"
}

fn return_wrapped(return_type: &str) -> bool {
    let trimmed = return_type.trim();
    trimmed.starts_with("Option") || trimmed.starts_with("Result")
}

fn return_integer(return_type: &str) -> bool {
    matches!(
        return_type.trim(),
        "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize"
    )
}

fn is_slice_type(ty: &str) -> bool {
    let trimmed = ty.trim();
    let body = trimmed
        .strip_prefix("&mut ")
        .or_else(|| trimmed.strip_prefix('&'))
        .unwrap_or(trimmed)
        .trim();
    body.starts_with('[')
}

fn is_string_type(ty: &str) -> bool {
    let trimmed = ty.trim();
    matches!(trimmed, "str" | "String" | "string") || trimmed.ends_with("str")
}

fn is_slice_or_string_type(ty: &str) -> bool {
    is_slice_type(ty) || is_string_type(ty)
}

fn param_has_type(
    context: &DecodeContext<'_>,
    name: &str,
    predicate: fn(&str) -> bool,
) -> bool {
    context
        .contract
        .params
        .iter()
        .any(|(param, ty)| param == name && predicate(ty))
}

fn is_slice_param(context: &DecodeContext<'_>, name: &str) -> bool {
    SLICE_NAMES.contains(&name) || param_has_type(context, name, is_slice_type)
}

fn last_ident(text: &str) -> Option<&str> {
    let trimmed = text.trim_end();
    let bytes = trimmed.as_bytes();
    let mut index = bytes.len();
    while index > 0 && (bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_') {
        index -= 1;
    }
    if index == bytes.len() {
        return None;
    }
    let ident = trimmed.get(index..)?;
    if ident
        .as_bytes()
        .first()
        .is_some_and(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    Some(ident)
}

fn ident_piece(piece: &str) -> Option<&str> {
    let trimmed = piece.trim();
    let mut bytes = trimmed.bytes();
    let first = bytes.next()?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    if !bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
        return None;
    }
    Some(trimmed)
}

fn number_piece(piece: &str) -> bool {
    let trimmed = piece.trim().trim_end_matches(';').trim();
    !trimmed.is_empty() && trimmed.parse::<i64>().is_ok()
}

fn return_tail(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut found = None;
    let mut index = 0_usize;
    while index.saturating_add(6) <= bytes.len() {
        if text.get(index..index.saturating_add(6)) == Some("return") {
            let before = index == 0
                || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_');
            let end = index.saturating_add(6);
            let after = end >= bytes.len()
                || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
            if before && after {
                found = Some(end);
            }
        }
        index = index.saturating_add(1);
    }
    found.and_then(|end| text.get(end..)).map(str::trim_start)
}

fn wrapped_expr(expr: &str) -> bool {
    let trimmed = expr.trim();
    ["Ok(", "Err(", "Some(", "None"]
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
}

fn trim_expr_tail(expr: &str) -> &str {
    expr.trim().trim_end_matches(|ch: char| {
        matches!(ch, '}' | ';' | ' ' | '\n' | '\r' | '\t')
    })
}

fn void_return_violation(beam: &Beam, piece: &str) -> bool {
    let trimmed = piece.trim();
    if let Some(rest) = piece.trim_start().strip_prefix("return") {
        let rest = rest.trim_start();
        if !rest.is_empty() && !rest.starts_with(';') {
            return true;
        }
    }
    last_ident(&beam.text) == Some("return") && !matches!(trimmed, ";" | "}" | "")
}

fn wrapped_return_violation(context: &DecodeContext<'_>, beam: &Beam, piece: &str) -> bool {
    let after_return = last_ident(&beam.text) == Some("return");
    let trimmed = piece.trim();
    if after_return {
        if number_piece(piece) {
            return true;
        }
        if let Some(ident) = ident_piece(piece)
            && is_slice_param(context, ident)
        {
            return true;
        }
    }
    if matches!(trimmed, "}" | ";") {
        let combined = format!("{}{}", beam.text, piece);
        if let Some(tail) = return_tail(&combined) {
            let expr = trim_expr_tail(tail);
            if !expr.is_empty() && !wrapped_expr(expr) {
                if number_piece(expr) {
                    return true;
                }
                if let Some(ident) = ident_piece(expr)
                    && is_slice_param(context, ident)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn int_return_violation(context: &DecodeContext<'_>, beam: &Beam, piece: &str) -> bool {
    let trimmed = piece.trim();
    if last_ident(&beam.text) == Some("return")
        && let Some(ident) = ident_piece(piece)
        && is_slice_param(context, ident)
    {
        return true;
    }
    if matches!(trimmed, "}" | ";") {
        let combined = format!("{}{}", beam.text, piece);
        if let Some(tail) = return_tail(&combined)
            && let Some(ident) = ident_piece(trim_expr_tail(tail))
            && is_slice_param(context, ident)
        {
            return true;
        }
    }
    false
}

fn arithmetic_violation(context: &DecodeContext<'_>, beam: &Beam, piece: &str) -> bool {
    let op = piece.trim();
    if !ARITHMETIC_OPS.contains(&op) {
        return false;
    }
    if beam.text.trim_end().ends_with('"') && op == "+" {
        return true;
    }
    let Some(prev) = last_ident(&beam.text) else {
        return false;
    };
    if matches!(prev, "return" | "let" | "var") {
        return false;
    }
    param_has_type(context, prev, is_slice_or_string_type) || SLICE_NAMES.contains(&prev)
}

pub(super) fn score_piece(context: &DecodeContext<'_>, beam: &Beam, piece: &str) -> i64 {
    let return_type = context.contract.return_type.trim();
    let violation = if return_void(return_type) {
        void_return_violation(beam, piece)
    } else if return_wrapped(return_type) {
        wrapped_return_violation(context, beam, piece)
    } else if return_integer(return_type) {
        int_return_violation(context, beam, piece)
    } else {
        false
    };
    if violation || arithmetic_violation(context, beam, piece) {
        -CONTRACT_PENALTY
    } else {
        0
    }
}

#[cfg(test)]
#[path = "neuro_agent_snn_contract_tests.rs"]
mod tests;
