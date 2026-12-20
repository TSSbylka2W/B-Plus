use bpc_typecheck::Ty;

pub const I64: &str = "i64";
pub const DOUBLE: &str = "double";
pub const PTR: &str = "ptr";
pub const VOID: &str = "void";

pub fn pointer_type(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Ref(_)
            | Ty::MutRef(_)
            | Ty::Ptr(_)
            | Ty::String
            | Ty::Fn { .. }
            | Ty::Null
            | Ty::Named(_)
            | Ty::Array { .. }
            | Ty::Vector { .. }
    )
}

pub fn scalar_type(ty: &Ty) -> &'static str {
    if pointer_type(ty) {
        PTR
    } else if matches!(ty, Ty::F32 | Ty::F64) {
        DOUBLE
    } else {
        I64
    }
}

pub fn call_scalar_type(ty: &Ty) -> &'static str {
    if pointer_type(ty) {
        PTR
    } else if matches!(ty, Ty::F32 | Ty::F64) {
        DOUBLE
    } else {
        I64
    }
}

pub fn decode_text(text: &str) -> String {
    let mut chars = text.chars().peekable();
    strip_prefix(&mut chars);
    let quote = match chars.peek().copied() {
        Some(quote @ ('"' | '\'')) => {
            let _ = chars.next();
            Some(quote)
        }
        _ => None,
    };
    let mut result = String::new();
    while let Some(character) = chars.next() {
        if character == '\\' {
            push_escape(&mut chars, &mut result);
            continue;
        }
        if Some(character) == quote {
            continue;
        }
        result.push(character);
    }
    result
}

fn strip_prefix(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    let prefix = {
        let mut probe = chars.clone().take(2);
        matches!(probe.next(), Some('b' | 'B')) && matches!(probe.next(), Some('"' | '\''))
    };
    if prefix {
        let _ = chars.next();
    }
}

fn push_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, result: &mut String) {
    match chars.next() {
        Some('n') => result.push('\n'),
        Some('r') => result.push('\r'),
        Some('t') => result.push('\t'),
        Some('0') => result.push('\0'),
        Some('\\') => result.push('\\'),
        Some('"') => result.push('"'),
        Some('\'') => result.push('\''),
        Some('x') => {
            let mut value = 0_u32;
            let mut digits = 0;
            while digits < 2 {
                let Some(next) = chars.peek().copied() else {
                    break;
                };
                let Some(digit) = next.to_digit(16) else {
                    break;
                };
                let _ = chars.next();
                value = value * 16 + digit;
                digits += 1;
            }
            if let Some(character) = char::from_u32(value) {
                result.push(character);
            }
        }
        Some(other) => result.push(other),
        None => {}
    }
}

pub fn escape_bytes(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len().saturating_mul(3));
    for byte in bytes {
        let _ = write!(out, "\\{byte:02X}");
    }
    out
}

pub fn range_bounds(range: (i64, i64)) -> Option<(i64, i64)> {
    if range.0 > range.1 {
        return None;
    }
    let upper = range.1.checked_add(1)?;
    Some((range.0, upper))
}

pub fn range_attribute(range: (i64, i64)) -> Option<String> {
    let (lo, hi) = range_bounds(range)?;
    Some(format!("range(i64 {lo}, {hi})"))
}
