use crate::callscan::{fn_name_from_signature, parse_calls_text};
use crate::ctxcode::append_line;
use crate::model::Vault;
use crate::text::clip_chars;
use crate::tree::{TreeEntry, parse_tree_entry};
use std::collections::BTreeSet;

const MAX_REFS: usize = 40;

fn entries(vault: &Vault) -> Vec<TreeEntry> {
    let mut out = Vec::new();
    for node in &vault.nodes {
        if !node.id.starts_with("tree-project-") {
            continue;
        }
        for line in node.body.lines() {
            if let Some(entry) = parse_tree_entry(line) {
                out.push(entry);
            }
        }
    }
    out
}

fn clean_symbol(symbol: &str) -> String {
    let trimmed = symbol.trim().trim_end_matches("()");
    trimmed
        .rsplit("::")
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_owned()
}

pub fn refs(vault: &Vault, symbol: &str, limit: usize) -> String {
    let needle = clean_symbol(symbol);
    if needle.is_empty() {
        return "`symbol` must not be empty".to_owned();
    }
    let all = entries(vault);
    let mut body = String::new();
    let mut defs = 0_usize;
    let mut calls = 0_usize;
    let mut files = BTreeSet::new();
    for entry in &all {
        for signature in &entry.signatures {
            let is_match = fn_name_from_signature(signature)
                .is_some_and(|name| name.eq_ignore_ascii_case(&needle));
            if is_match && defs < MAX_REFS {
                append_line(
                    &mut body,
                    &format!("def: {} {}", entry.path, clip_chars(signature, 180)),
                    limit,
                );
                defs += 1;
                files.insert(entry.path.clone());
            }
        }
    }
    for entry in &all {
        for span in parse_calls_text(&entry.calls) {
            if calls >= MAX_REFS {
                break;
            }
            if span.name.eq_ignore_ascii_case(&needle)
                || !span
                    .calls
                    .iter()
                    .any(|callee| callee.eq_ignore_ascii_case(&needle))
            {
                continue;
            }
            let site = span
                .sites
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&needle))
                .map_or(span.line, |(_, line)| *line);
            append_line(
                &mut body,
                &format!("call: {}:{} in {}", entry.path, site, span.name),
                limit,
            );
            calls += 1;
            files.insert(entry.path.clone());
        }
    }
    if defs == 0 && calls == 0 {
        return format!("no references for `{needle}`; try mem7d_search(\"{needle}\")");
    }
    let header = format!(
        "REFS `{needle}`: {defs} def(s), {calls} call site(s) in {} file(s)",
        files.len()
    );
    format!("{header}\n{body}")
}

#[cfg(test)]
mod tests {
    use super::refs;
    use crate::model::Vault;
    use crate::tree::{entry_from_source, format_tree_entry, nodes_from_entries};

    #[test]
    fn finds_definitions_and_call_sites() {
        let source = "pub fn alpha() -> i64 {\n    beta()\n}\npub fn beta() -> i64 {\n    7\n}\n";
        let entry = entry_from_source("crates/demo/src/lib.rs", source);
        let lines = vec![format_tree_entry(&entry)];
        let mut vault = Vault::new();
        for node in nodes_from_entries(&lines) {
            let _ = vault.insert(node);
        }
        let beta = refs(&vault, "beta", 4000);
        assert!(beta.contains("def: crates/demo/src/lib.rs"), "{beta}");
        assert!(
            beta.contains("call: crates/demo/src/lib.rs:2 in alpha"),
            "{beta}"
        );
        let missing = refs(&vault, "gamma", 4000);
        assert!(missing.contains("no references"), "{missing}");
    }
}
