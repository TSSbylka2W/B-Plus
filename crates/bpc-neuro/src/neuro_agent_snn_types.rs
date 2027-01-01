#[cfg(test)]
use crate::verify_pool_types::CodeLanguage;

pub(super) fn numeric_type(text: &str) -> bool {
    matches!(
        text.trim(),
        "i8" | "i16"
            | "i32"
            | "i64"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "usize"
            | "f32"
            | "f64"
    )
}

pub(super) fn integer_type(text: &str) -> bool {
    numeric_type(text) && !matches!(text.trim(), "f32" | "f64")
}

pub(super) fn option_inner(ty: &str) -> Option<&str> {
    ty.trim()
        .strip_prefix("Option<")?
        .strip_suffix('>')
        .map(str::trim)
}

#[cfg(test)]
fn slice_element(ty: &str) -> Option<&str> {
    let trimmed = ty
        .trim()
        .strip_prefix("&mut ")
        .or_else(|| ty.trim().strip_prefix('&'))
        .unwrap_or_else(|| ty.trim())
        .trim();
    let rest = trimmed.strip_prefix('[')?;
    let close = rest.find(']')?;
    let inner = rest.get(..close)?.trim();
    let tail = rest.get(close.saturating_add(1)..).unwrap_or("").trim();
    if tail.is_empty() {
        Some(inner.split(';').next().unwrap_or("").trim())
    } else {
        Some(tail)
    }
}

#[cfg(test)]
fn cast_expr(expr: &str, from: &str, target: &str, language: CodeLanguage) -> String {
    if from.trim() == target.trim() || language != CodeLanguage::Rust {
        return expr.to_owned();
    }
    if numeric_type(from) && numeric_type(target) {
        format!("{expr} as {target}")
    } else {
        expr.to_owned()
    }
}

#[cfg(test)]
fn slice_lookup(
    buffer: &str,
    buffer_type: &str,
    index: &str,
    index_type: &str,
    ret: &str,
    language: CodeLanguage,
) -> Option<String> {
    let element = slice_element(buffer_type)?;
    if !numeric_type(element) || !numeric_type(ret) {
        return None;
    }
    match language {
        CodeLanguage::Rust => {
            let idx = cast_expr(index, index_type, "usize", language);
            let lookup = format!("*{buffer}.get({idx}).unwrap_or(&0)");
            Some(cast_expr(&lookup, element, ret, language))
        }
        CodeLanguage::BPlus => Some(format!("{buffer}[{index}]")),
    }
}

#[cfg(test)]
fn loop_body(buffer: &str, buffer_type: &str, ret: &str, language: CodeLanguage) -> Option<String> {
    let element = slice_element(buffer_type)?;
    if language != CodeLanguage::Rust || !numeric_type(element) || !numeric_type(ret) {
        return None;
    }
    let value = cast_expr(&format!("{buffer}[index]"), element, ret, language);
    Some(format!(
        "let mut acc: {ret} = 0;\n    let mut index: usize = 0;\n    while index < {buffer}.len() {{\n        acc += {value};\n        index += 1;\n    }}\n    return acc\n}}"
    ))
}

#[cfg(test)]
#[path = "neuro_agent_snn_types_tests.rs"]
mod tests;
