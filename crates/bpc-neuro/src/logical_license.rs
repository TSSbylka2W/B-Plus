use crate::decoder_guard::{header_text, parse_contract};
const KEYWORDS: [&str; 36] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "while",
];
const PRIMITIVES: [&str; 17] = [
    "bool", "char", "f32", "f64", "i8", "i16", "i32", "i64", "i128", "isize", "str", "u8", "u16",
    "u32", "u64", "u128", "usize",
];
const PRELUDE: [&str; 18] = [
    "Box", "Err", "None", "Ok", "Option", "Result", "Some", "String", "Vec", "u8", "u16", "u32",
    "u64", "i8", "i16", "i32", "i64", "len",
];
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LicenseState {
    pub params: Vec<(String, String)>,
    pub lifetimes: Vec<String>,
    pub return_type: String,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct LocalBinding {
    name: String,
    ty: String,
    depth: i32,
}
fn ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}
fn parse_lifetimes(header: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(open) = header.find('<') else {
        return out;
    };
    let Some(close) = header.get(open..).and_then(|tail| tail.find('>')) else {
        return out;
    };
    let inside = header.get(open + 1..open + close).unwrap_or("");
    for part in inside.split(',') {
        let trimmed = part.trim();
        let Some(rest) = trimmed.strip_prefix('\'') else {
            continue;
        };
        let name: String = rest.chars().take_while(|ch| ident_char(*ch)).collect();
        if name.is_empty() {
            continue;
        }
        let lifetime = format!("'{name}");
        if !out.contains(&lifetime) {
            out.push(lifetime);
        }
    }
    out
}
fn return_kind(ty: &str) -> u8 {
    let trimmed = ty.trim();
    if matches!(
        trimmed,
        "i8" | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
    ) {
        1
    } else if matches!(trimmed, "f32" | "f64") {
        2
    } else if trimmed == "bool" {
        3
    } else if trimmed.is_empty() || trimmed == "()" || trimmed == "void" {
        4
    } else {
        0
    }
}
fn direct_return_compatible(var_ty: &str, ret_ty: &str) -> bool {
    let ret = return_kind(ret_ty);
    if ret == 0 || ret == 4 {
        return true;
    }
    let var = return_kind(var_ty);
    if ret == 3 {
        return var == 1 || var == 2 || var == 3 || var_ty.trim() == "bool";
    }
    var == ret || (matches!(ret, 1 | 2) && var == 1)
}
fn depth_at(prefix: &str) -> i32 {
    let mut depth = 0_i32;
    let mut in_string = false;
    let mut escaped = false;
    for ch in prefix.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
        } else if ch == '{' {
            depth = depth.saturating_add(1);
        } else if ch == '}' {
            depth = depth.saturating_sub(1);
        }
    }
    depth.max(0)
}
fn parse_type_prefix(text: &str) -> String {
    let trimmed = text.trim_start();
    let mut depth = 0_i32;
    let mut end = 0_usize;
    for (offset, ch) in trimmed.char_indices() {
        match ch {
            '<' | '[' | '(' => depth = depth.saturating_add(1),
            '>' | ']' | ')' => depth = depth.saturating_sub(1),
            '=' | ';' if depth <= 0 => {
                end = offset;
                break;
            }
            _ => end = offset.saturating_add(ch.len_utf8()),
        }
    }
    trimmed.get(..end).unwrap_or(trimmed).trim().to_owned()
}
fn scan_locals(prefix: &str) -> Vec<LocalBinding> {
    let bytes = prefix.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0_i32;
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = bytes[index];
        match byte {
            b'"' => {
                index = index.saturating_add(1);
                while index < bytes.len() {
                    if bytes[index] == b'\\' {
                        index = index.saturating_add(2);
                        continue;
                    }
                    if bytes[index] == b'"' {
                        index = index.saturating_add(1);
                        break;
                    }
                    index = index.saturating_add(1);
                }
                continue;
            }
            b'{' => depth = depth.saturating_add(1),
            b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        let boundary = index == 0 || !ident_char(char::from(bytes[index - 1]));
        if boundary
            && prefix
                .get(index..)
                .is_some_and(|tail| tail.starts_with("let"))
        {
            let after_keyword = index.saturating_add(3);
            let after_boundary = bytes
                .get(after_keyword)
                .is_none_or(|next| !ident_char(char::from(*next)));
            if after_boundary {
                let rest = prefix.get(after_keyword..).unwrap_or("").trim_start();
                let rest = rest.strip_prefix("mut ").unwrap_or(rest).trim_start();
                let name: String = rest.chars().take_while(|ch| ident_char(*ch)).collect();
                if !name.is_empty() && !name.as_bytes()[0].is_ascii_digit() {
                    let tail = rest.get(name.len()..).unwrap_or("").trim_start();
                    let ty = tail
                        .strip_prefix(':')
                        .map_or_else(|| "i64".to_owned(), parse_type_prefix);
                    out.push(LocalBinding {
                        name,
                        ty,
                        depth: depth.max(0),
                    });
                }
            }
        }
        index = index.saturating_add(1);
    }
    out
}
fn word_ident(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return None;
    }
    if trimmed.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return None;
    }
    Some(trimmed)
}
fn reserved_ident(name: &str) -> bool {
    KEYWORDS.contains(&name) || PRIMITIVES.contains(&name) || PRELUDE.contains(&name)
}
impl LicenseState {
    pub fn from_signature(signature: &str) -> Self {
        let header = header_text(signature);
        let contract = parse_contract(signature);
        Self {
            params: contract.params,
            lifetimes: parse_lifetimes(&header),
            return_type: contract.return_type,
        }
    }
    fn lifetime_allowed(&self, lifetime: &str) -> bool {
        lifetime == "'static"
            || lifetime == "'_"
            || self.lifetimes.iter().any(|item| item == lifetime)
    }
    fn local_binding(&self, prefix: &str, name: &str) -> Option<(String, bool)> {
        let depth = depth_at(prefix);
        let locals = scan_locals(prefix);
        let active = locals
            .iter()
            .rev()
            .find(|item| item.name == name && item.depth <= depth);
        if let Some(binding) = active {
            return Some((binding.ty.clone(), true));
        }
        let closed = locals
            .iter()
            .rev()
            .find(|item| item.name == name && item.depth > depth);
        if let Some(binding) = closed {
            return Some((binding.ty.clone(), false));
        }
        self.params
            .iter()
            .find(|(param, _)| param == name)
            .map(|(_, ty)| (ty.clone(), true))
    }
    pub fn permits(&self, prefix: &str, piece: &str) -> bool {
        let trimmed = piece.trim();
        if trimmed.is_empty() {
            return true;
        }
        if trimmed.starts_with('\'') {
            let name: String = trimmed
                .trim_start_matches('\'')
                .chars()
                .take_while(|ch| ident_char(*ch))
                .collect();
            if !name.is_empty() {
                return self.lifetime_allowed(&format!("'{name}"));
            }
        }
        let Some(name) = word_ident(trimmed) else {
            return true;
        };
        if reserved_ident(name) {
            return true;
        }
        if let Some((ty, active)) = self.local_binding(prefix, name) {
            if !active {
                return false;
            }
            if prefix.trim_end().ends_with("return")
                && !direct_return_compatible(&ty, &self.return_type)
            {
                return false;
            }
        }
        true
    }
}
pub fn zero_illegal(
    state: &LicenseState,
    prefix: &str,
    candidates: &[(u32, &str)],
    logits: &mut [i64],
) -> usize {
    let mut masked = 0_usize;
    for &(id, piece) in candidates {
        if state.permits(prefix, piece) {
            continue;
        }
        if let Some(slot) = logits.get_mut(usize::try_from(id).unwrap_or(usize::MAX)) {
            *slot = 0;
            masked = masked.saturating_add(1);
        }
    }
    masked
}
#[cfg(test)]
#[path = "logical_license_tests.rs"]
mod tests;
