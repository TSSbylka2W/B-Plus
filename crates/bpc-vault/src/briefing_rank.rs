use crate::ctxcode::signature_symbol;
use crate::model::Vault;
use crate::ranking::score_text;
use crate::text::{clip_chars, is_stopword, occurrences};
use crate::tree::TreeEntry;
use std::collections::BTreeSet;

fn is_code_token(term: &str) -> bool {
    let bytes = term.as_bytes();
    bytes.len() == 5 && bytes.starts_with(b"e0") && bytes.iter().skip(2).all(u8::is_ascii_digit)
}

pub fn task_tokens(task: &str) -> Vec<String> {
    occurrences(task)
        .into_iter()
        .filter(|token| token.chars().count() >= 3 && !is_stopword(token))
        .collect()
}

fn path_stem(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    base.strip_suffix(".rs")
        .or_else(|| base.strip_suffix(".bplus"))
        .unwrap_or(base)
        .to_owned()
}

pub fn path_boost(entry_path: &str, identifiers: &[String], tokens: &[String]) -> usize {
    let path = entry_path.to_lowercase();
    let stem = path_stem(&path);
    let parts: Vec<&str> = path.split('/').collect();
    let mut boost = 0_usize;
    for identifier in identifiers {
        if path == *identifier || path.ends_with(identifier.as_str()) {
            boost += 80;
        } else if identifier.chars().count() >= 4 && path.contains(identifier.as_str()) {
            boost += 14;
        }
        if stem == *identifier {
            boost += 60;
        }
    }
    for token in tokens {
        if token.chars().count() >= 4 {
            if path.contains(token.as_str()) {
                boost += 10;
            }
            if stem.contains(token.as_str()) {
                boost += 15;
            }
        } else if parts.contains(&token.as_str()) {
            boost += 10;
        }
        let crate_hit = parts
            .iter()
            .any(|part| *part == token.as_str() || part.ends_with(&format!("-{token}")));
        if crate_hit {
            boost += 25;
        }
    }
    boost
}

fn identifier_matches(identifiers: &[String], name: &str) -> bool {
    identifiers
        .iter()
        .any(|identifier| identifier == name || identifier.rsplit("::").next() == Some(name))
}

pub fn definition_boost(entry: &TreeEntry, identifiers: &[String]) -> usize {
    let mut boosted = 0_usize;
    for signature in &entry.signatures {
        let Some(name) = signature_symbol(signature) else {
            continue;
        };
        let lower = name.to_lowercase();
        if lower.chars().count() >= 4 && identifier_matches(identifiers, &lower) {
            boosted += 45;
        }
    }
    boosted
}

fn pick_signatures(
    entry: &TreeEntry,
    terms: &BTreeSet<String>,
    identifiers: &[String],
) -> Vec<String> {
    let mut scored: Vec<(usize, usize, String)> = entry
        .signatures
        .iter()
        .enumerate()
        .map(|(index, sig)| {
            let mut score = score_text(terms, sig);
            if let Some(name) = signature_symbol(sig) {
                let lower = name.to_lowercase();
                if lower.chars().count() >= 4 && identifier_matches(identifiers, &lower) {
                    score += 20;
                }
            }
            (score, index, sig.clone())
        })
        .collect();
    scored.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    let mut chosen: Vec<(usize, String)> = scored
        .into_iter()
        .filter(|(score, _, _)| *score > 0)
        .take(3)
        .map(|(_, index, sig)| (index, sig))
        .collect();
    if chosen.is_empty() {
        chosen = entry
            .signatures
            .iter()
            .enumerate()
            .take(2)
            .map(|(index, sig)| (index, sig.clone()))
            .collect();
    }
    chosen.sort_by_key(|(index, _)| *index);
    chosen
        .into_iter()
        .map(|(_, sig)| clip_chars(&sig, 150))
        .collect()
}

pub fn render_file(
    entry: &TreeEntry,
    terms: &BTreeSet<String>,
    identifiers: &[String],
) -> Vec<String> {
    let mut lines = vec![format!("- {} [lines={}]", entry.path, entry.lines)];
    for signature in pick_signatures(entry, terms, identifiers) {
        lines.push(format!("  {signature}"));
    }
    if !entry.imports.is_empty() {
        lines.push(format!("  imports: {}", clip_chars(&entry.imports, 170)));
    }
    if !entry.calls.is_empty() {
        lines.push(format!("  calls: {}", clip_chars(&entry.calls, 150)));
    }
    if !entry.called_by.is_empty() {
        lines.push(format!(
            "  called_by: {}",
            clip_chars(&entry.called_by, 150)
        ));
    }
    lines
}

fn clean_path_token(token: &str) -> &str {
    token.trim_matches(|ch: char| {
        !(ch.is_ascii_alphanumeric() || matches!(ch, '/' | '_' | '-' | '.'))
    })
}

pub fn extract_paths(text: &str) -> Vec<String> {
    let mut paths = BTreeSet::new();
    for raw in text.split(|ch: char| {
        ch.is_whitespace()
            || matches!(
                ch,
                '`' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';' | ':'
            )
    }) {
        let token = clean_path_token(raw);
        let ext = std::path::Path::new(token)
            .extension()
            .and_then(|value| value.to_str());
        if token.contains('/') && matches!(ext, Some("rs" | "bplus")) {
            paths.insert(token.to_lowercase());
        }
    }
    paths.into_iter().collect()
}

pub fn ecode_paths(vault: &Vault, tokens: &[String]) -> BTreeSet<String> {
    let codes: Vec<&str> = tokens
        .iter()
        .filter(|token| is_code_token(token))
        .map(String::as_str)
        .collect();
    let mut paths = BTreeSet::new();
    if codes.is_empty() {
        return paths;
    }
    for node in &vault.nodes {
        if !node.id.starts_with("strict-") {
            continue;
        }
        for line in node.body.lines() {
            let lower = line.to_lowercase();
            if !codes.iter().any(|code| lower.contains(code)) {
                continue;
            }
            let Some(start) = line.find('[') else {
                continue;
            };
            let Some(rest) = line.get(start + 1..) else {
                continue;
            };
            let Some(end) = rest.find(']') else {
                continue;
            };
            let location = &rest[..end];
            let path = location.rsplit_once(':').map_or(location, |(left, _)| left);
            if !path.is_empty() {
                paths.insert(path.to_lowercase());
            }
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::extract_paths;

    #[test]
    fn extracts_source_paths_from_text() {
        let paths = extract_paths(
            "in (`crates/bpc-vault/src/sync.rs`) and crates/bpc-mem-mcp/src/vault_io.rs; done",
        );
        assert_eq!(
            paths,
            vec![
                "crates/bpc-mem-mcp/src/vault_io.rs".to_owned(),
                "crates/bpc-vault/src/sync.rs".to_owned()
            ]
        );
    }
}
