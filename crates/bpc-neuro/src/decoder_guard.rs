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
    if name.is_empty() {
        return None;
    }
    Some((name.to_owned(), ty.to_owned()))
}

pub fn parse_contract(signature: &str) -> Contract {
    let mut contract = Contract::default();
    let header = signature
        .lines()
        .map(str::trim)
        .find(|line| line.contains("fn "))
        .unwrap_or_else(|| signature.trim());
    if let Some(fn_pos) = header.find("fn ") {
        let rest = header.get(fn_pos.saturating_add(3)..).unwrap_or("");
        rest.split(['(', ' ', '<'])
            .next()
            .unwrap_or("solution")
            .clone_into(&mut contract.name);
    }
    if let Some(open) = header.find('(')
        && let Some(close) = header.get(open..).and_then(|tail| tail.find(')'))
    {
        let inside = header.get(open + 1..open + close).unwrap_or("");
        contract.params = inside.split(',').filter_map(parse_param).collect();
    }
    if let Some(pos) = header.find("->") {
        header
            .get(pos.saturating_add(2)..)
            .unwrap_or("")
            .split(['{', ';'])
            .next()
            .unwrap_or("")
            .trim()
            .clone_into(&mut contract.return_type);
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
    if return_type == "bool" {
        " == "
    } else {
        " + "
    }
}

pub fn literal_candidates(return_type: &str) -> &'static [&'static str] {
    match return_type {
        "bool" => &["true", "false"],
        "string" | "&str" => &["\"\""],
        _ => &["0", "1"],
    }
}

pub fn merge_language(mut contract: Contract, language: CodeLanguage) -> Contract {
    contract.language = Some(language);
    contract
}
