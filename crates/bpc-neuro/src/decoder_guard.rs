pub use crate::decoder_style::{ROBOT_CLICHES, VoiceDecoder};
use crate::verify_pool_types::CodeLanguage;
use crate::verify_rust::check_rust_syntax;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Contract {
    pub language: Option<CodeLanguage>,
    pub params: Vec<(String, String)>,
    pub return_type: String,
    pub name: String,
}

fn parse_param(part: &str) -> Option<(String, String)> {
    let trimmed = part.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (name, ty) = match trimmed.split_once(':') {
        Some((left, right)) => (left.trim(), right.trim()),
        None => (trimmed, "i64"),
    };
    let name = name.strip_prefix("mut ").unwrap_or(name).trim();
    if name.is_empty() {
        return None;
    }
    Some((name.to_owned(), ty.to_owned()))
}

fn matching_paren(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0_i32;
    for (offset, ch) in text.get(open..)?.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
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
                parts.push(text.get(start..index).unwrap_or(""));
                start = index.saturating_add(1);
            }
            _ => {}
        }
    }
    if let Some(tail) = text.get(start..) {
        parts.push(tail);
    }
    parts
}

pub fn header_text(signature: &str) -> String {
    let line = signature
        .lines()
        .map(str::trim)
        .find(|line| line.contains("fn "))
        .unwrap_or_else(|| signature.trim());
    let mut round = 0_i32;
    let mut square = 0_i32;
    let mut angle = 0_i32;
    let mut end = line.len();
    for (offset, ch) in line.char_indices() {
        match ch {
            '(' => round += 1,
            ')' => round -= 1,
            '[' => square += 1,
            ']' => square -= 1,
            '<' => angle += 1,
            '>' if angle > 0 => angle -= 1,
            '{' | ';' if round == 0 && square == 0 && angle == 0 => {
                end = offset;
                break;
            }
            _ => {}
        }
    }
    line.get(..end)
        .unwrap_or(line)
        .trim()
        .trim_end_matches("->")
        .trim()
        .to_owned()
}

fn top_level_arrow(text: &str) -> Option<usize> {
    let mut round = 0_i32;
    let mut square = 0_i32;
    let mut angle = 0_i32;
    let bytes = text.as_bytes();
    let mut index = 0_usize;
    while index < bytes.len() {
        let ch = char::from(bytes[index]);
        match ch {
            '(' => round += 1,
            ')' => round -= 1,
            '[' => square += 1,
            ']' => square -= 1,
            '<' => angle += 1,
            '>' if angle > 0 => angle -= 1,
            '-' if round == 0
                && square == 0
                && angle == 0
                && bytes.get(index + 1) == Some(&b'>') =>
            {
                return Some(index);
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn return_type_tail(text: &str) -> &str {
    let mut round = 0_i32;
    let mut square = 0_i32;
    let mut angle = 0_i32;
    for (offset, ch) in text.char_indices() {
        match ch {
            '(' => round += 1,
            ')' => round -= 1,
            '[' => square += 1,
            ']' => square -= 1,
            '<' => angle += 1,
            '>' if angle > 0 => angle -= 1,
            '{' | ';' if round == 0 && square == 0 && angle == 0 => {
                return text.get(..offset).unwrap_or(text).trim();
            }
            _ => {}
        }
    }
    text.trim()
}

pub fn parse_contract(signature: &str) -> Contract {
    let mut contract = Contract::default();
    let header = header_text(signature);
    if let Some(fn_pos) = header.find("fn ") {
        let rest = header.get(fn_pos.saturating_add(3)..).unwrap_or("");
        rest.split(['(', ' ', '<'])
            .next()
            .unwrap_or("solution")
            .clone_into(&mut contract.name);
    }
    let open = header.find('(');
    let close = open.and_then(|position| matching_paren(&header, position));
    if let (Some(open), Some(close)) = (open, close) {
        let inside = header.get(open + 1..close).unwrap_or("");
        contract.params = split_top_level(inside)
            .into_iter()
            .filter_map(parse_param)
            .collect();
    }
    if let Some(close) = close {
        let tail = header.get(close + 1..).unwrap_or("");
        if let Some(pos) = top_level_arrow(tail) {
            let after = tail.get(pos.saturating_add(2)..).unwrap_or("");
            return_type_tail(after).clone_into(&mut contract.return_type);
        }
    } else if let Some(pos) = top_level_arrow(&header) {
        let after = header.get(pos.saturating_add(2)..).unwrap_or("");
        return_type_tail(after).clone_into(&mut contract.return_type);
    }
    contract
}

pub fn signature_param_name(signature: &str, index: usize) -> Option<String> {
    parse_contract(signature)
        .params
        .get(index)
        .map(|(name, _)| name.clone())
}

pub fn delimiter_balance(source: &str) -> Option<i32> {
    let bytes = source.as_bytes();
    let mut stack = Vec::new();
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'"' {
            index += 1;
            let mut closed = false;
            while index < bytes.len() {
                if bytes[index] == b'\\' {
                    index += 2;
                    continue;
                }
                if bytes[index] == b'"' {
                    closed = true;
                    index += 1;
                    break;
                }
                index += 1;
            }
            if !closed {
                return None;
            }
            continue;
        }
        match byte {
            b'(' | b'[' | b'{' => stack.push(byte),
            b')' | b']' | b'}' => {
                let open = stack.pop()?;
                let expected = match byte {
                    b')' => b'(',
                    b']' => b'[',
                    _ => b'{',
                };
                if open != expected {
                    return None;
                }
            }
            _ => {}
        }
        index += 1;
    }
    Some(i32::try_from(stack.len()).unwrap_or(0))
}

pub fn bplus_lex_valid(source: &str) -> bool {
    let tokens = bpc_lexer::Lexer::new(source, 0).lex();
    tokens
        .iter()
        .all(|token| !matches!(token.kind(), bpc_lexer::TokenKind::ErrorToken))
}

pub fn prefix_accepts(language: CodeLanguage, prefix: &str) -> bool {
    if delimiter_balance(prefix).is_none() {
        return false;
    }
    match language {
        CodeLanguage::BPlus => bplus_lex_valid(prefix),
        CodeLanguage::Rust => check_rust_syntax(prefix)
            .iter()
            .all(|item| item.code == "E-DELIM" || item.code == "E-COMMENT"),
    }
}

pub fn type_compatible(param_type: &str, return_type: &str) -> bool {
    if param_type == return_type {
        return true;
    }
    let numeric = |text: &str| {
        matches!(
            text,
            "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize" | "isize"
        )
    };
    numeric(param_type) && numeric(return_type)
}

pub fn operator_for(return_type: &str) -> &'static str {
    match return_type.trim() {
        "bool" => " == ",
        "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize" | "f32"
        | "f64" => " + ",
        _ => "",
    }
}

pub fn literal_candidates(return_type: &str) -> &'static [&'static str] {
    match return_type.trim() {
        "bool" => &["true", "false"],
        "string" | "&str" => &["\"\""],
        "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize" | "f32"
        | "f64" => &["0", "1"],
        _ => &[],
    }
}

pub fn merge_language(mut contract: Contract, language: CodeLanguage) -> Contract {
    contract.language = Some(language);
    contract
}

#[cfg(test)]
#[path = "decoder_guard_tests.rs"]
mod tests;
