use crate::model::{Node, Vault};
use crate::text::occurrences;
use std::path::Path;

pub const MAX_NOTE_CHARS: usize = 600;

fn clean_token(raw: &str) -> &str {
    raw.trim_matches(|ch: char| {
        matches!(
            ch,
            '"' | '\'' | '`' | '(' | ')' | '[' | ']' | ',' | ';' | ':' | '.'
        )
    })
}

pub fn extract_paths(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split_whitespace() {
        let token = clean_token(raw);
        let normalized = token.trim_end_matches('.').replace('\\', "/");
        let extension = Path::new(&normalized)
            .extension()
            .and_then(|ext| ext.to_str());
        let known_ext = matches!(
            extension,
            Some("rs" | "bplus" | "md" | "toml" | "json" | "jsonc")
        );
        if ((normalized.contains('/') && known_ext) || normalized.starts_with("AGENTS/"))
            && !out.contains(&normalized)
        {
            out.push(normalized);
        }
    }
    out
}

pub fn extract_ecodes(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0_usize;
    while index + 5 <= bytes.len() {
        let slice = &bytes[index..index + 5];
        let is_code = matches!(slice.first(), Some(b'e' | b'E'))
            && slice.get(1) == Some(&b'0')
            && slice.iter().skip(2).all(u8::is_ascii_digit);
        let boundary = index == 0
            || !bytes
                .get(index - 1)
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
        if is_code && boundary {
            if let Ok(code) = std::str::from_utf8(slice) {
                let upper = code.to_ascii_uppercase();
                if !out.contains(&upper) {
                    out.push(upper);
                }
            }
            index += 5;
            continue;
        }
        index += 1;
    }
    out
}

fn knowledge_text(vault: &Vault) -> String {
    let mut text = String::new();
    for node in &vault.nodes {
        if node.id.starts_with("mem-") {
            continue;
        }
        text.push_str(&node.id);
        text.push(' ');
        text.push_str(&node.title);
        text.push(' ');
        text.push_str(&node.body);
        text.push('\n');
    }
    text
}

fn symbol_exists(vault: &Vault, fact: &str) -> bool {
    let knowledge = knowledge_text(vault);
    let tokens = occurrences(fact);
    let mut index = 0_usize;
    while index < tokens.len() {
        let token = &tokens[index];
        let next = tokens.get(index + 1);
        if token == "fn"
            && let Some(name) = next
            && name.chars().count() >= 3
            && !knowledge.contains(name)
        {
            return false;
        }
        index += 1;
    }
    for raw in fact.split('`').skip(1).step_by(2) {
        let trimmed = raw.trim();
        if let Some(name) = trimmed.strip_suffix("()")
            && name.chars().count() >= 3
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            && !knowledge.contains(name)
        {
            return false;
        }
    }
    true
}

fn validate_references(root: &Path, vault: &Vault, fact: &str) -> Result<(), String> {
    for path in extract_paths(fact) {
        if !root.join(&path).is_file() {
            return Err(format!(
                "rejected: path does not exist in workspace: {path}"
            ));
        }
    }
    let knowledge = knowledge_text(vault);
    for code in extract_ecodes(fact) {
        if !knowledge.contains(&code) {
            return Err(format!(
                "rejected: E-code does not exist in workspace: {code}"
            ));
        }
    }
    if !symbol_exists(vault, fact) {
        return Err("rejected: symbol does not exist in workspace".to_owned());
    }
    Ok(())
}

pub fn validate_note(root: &Path, vault: &Vault, fact: &str) -> Result<(), String> {
    if fact.chars().count() > MAX_NOTE_CHARS {
        return Err(format!(
            "rejected: note exceeds {MAX_NOTE_CHARS} chars; store one compact Симптом -> Причина -> Как проверять"
        ));
    }
    validate_references(root, vault, fact)
}

pub fn note_is_fresh(root: &Path, vault: &Vault, node: &Node) -> bool {
    validate_references(root, vault, &node.body).is_ok()
}
