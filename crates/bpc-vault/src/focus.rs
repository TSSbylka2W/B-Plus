use crate::ranking::{query_terms, score_text};
use crate::store::NodeRef;
use crate::symindex::SymbolRef;
use crate::text::clip_chars;
use crate::tree::{TreeEntry, parse_tree_entry};
use std::collections::BTreeSet;
use std::fmt::Write;

const MAX_ENTRIES: usize = 2;
const MAX_SIGS: usize = 3;

fn range_prefix(start: u32, end: u32) -> String {
    format!("L{start}..{end} ")
}

fn entry_refs_match(entry: &TreeEntry, refs: &[SymbolRef]) -> Vec<String> {
    let mut matched = Vec::new();
    for signature in &entry.signatures {
        if refs
            .iter()
            .any(|item| signature.starts_with(&range_prefix(item.start, item.end)))
            && !matched.contains(signature)
        {
            matched.push(signature.clone());
        }
    }
    matched
}

fn pick_signatures(entry: &TreeEntry, terms: &BTreeSet<String>, matched: &[String]) -> Vec<String> {
    if !matched.is_empty() {
        return matched.iter().take(MAX_SIGS).cloned().collect();
    }
    let mut scored: Vec<(usize, usize, String)> = entry
        .signatures
        .iter()
        .enumerate()
        .map(|(index, signature)| (score_text(terms, signature), index, signature.clone()))
        .collect();
    scored.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    let mut chosen: Vec<(usize, String)> = scored
        .into_iter()
        .filter(|(score, _, _)| *score > 0)
        .take(MAX_SIGS)
        .map(|(_, index, signature)| (index, signature))
        .collect();
    if chosen.is_empty() {
        chosen = entry
            .signatures
            .iter()
            .enumerate()
            .take(MAX_SIGS)
            .map(|(index, signature)| (index, signature.clone()))
            .collect();
    }
    chosen.sort_by_key(|(index, _)| *index);
    chosen.into_iter().map(|(_, signature)| signature).collect()
}

fn render_entry(entry: &TreeEntry, terms: &BTreeSet<String>, matched: &[String]) -> String {
    let mut out = format!("- {} [lines={}]", entry.path, entry.lines);
    if !entry.imports.is_empty() {
        let _ = write!(out, "\n  imports: {}", clip_chars(&entry.imports, 180));
    }
    for signature in pick_signatures(entry, terms, matched) {
        let cap = if matched.is_empty() { 240 } else { 700 };
        let _ = write!(out, "\n  {}", clip_chars(&signature, cap));
    }
    if !entry.calls.is_empty() {
        let _ = write!(out, "\n  calls: {}", clip_chars(&entry.calls, 200));
    }
    if !entry.called_by.is_empty() {
        let _ = write!(out, "\n  called_by: {}", clip_chars(&entry.called_by, 160));
    }
    out
}

pub fn render_tree_focus(
    node: &NodeRef<'_>,
    raw_query: &str,
    refs: &[SymbolRef],
) -> Option<String> {
    if !node.id.starts_with("tree-project-") {
        return None;
    }
    let terms = query_terms(raw_query);
    let mut chosen: Vec<(TreeEntry, Vec<String>)> = Vec::new();
    for line in node.body.lines() {
        let Some(entry) = parse_tree_entry(line) else {
            continue;
        };
        let matched = entry_refs_match(&entry, refs);
        if !matched.is_empty() && chosen.len() < MAX_ENTRIES {
            chosen.push((entry, matched));
        }
    }
    let mut extra: Vec<(usize, TreeEntry)> = Vec::new();
    for line in node.body.lines() {
        let Some(entry) = parse_tree_entry(line) else {
            continue;
        };
        if chosen.iter().any(|(picked, _)| picked.path == entry.path) {
            continue;
        }
        let compact = crate::tree::format_tree_entry_compact(&entry);
        let score = score_text(&terms, &compact);
        if score > 0 {
            extra.push((score, entry));
        }
    }
    extra.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.path.cmp(&right.1.path))
    });
    for (_, entry) in extra {
        if chosen.len() >= MAX_ENTRIES {
            break;
        }
        chosen.push((entry, Vec::new()));
    }
    if chosen.is_empty() {
        return None;
    }
    let mut out = String::from("FOCUS:");
    for (entry, matched) in chosen {
        out.push('\n');
        out.push_str(&render_entry(&entry, &terms, &matched));
    }
    Some(out)
}
