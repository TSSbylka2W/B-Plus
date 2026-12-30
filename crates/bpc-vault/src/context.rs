use crate::context_links::{
    append_alternatives, append_callees, append_callers, append_neighbors,
};
use crate::corpus::{CORE_LAYERS, allows, effective_layers};
use crate::ctxcode::{
    append_line, append_line_target, append_primary, read_source_lines, signature_symbol,
    split_target_line,
};
use crate::model::Vault;
use crate::nodetarget::append_node_target;
use crate::text::{clip_chars, occurrences};
use crate::traceview::find_trace_hits;
use crate::tree::{TreeEntry, parse_tree_entry};
use std::path::Path;

const DEFAULT_CONTEXT_CHARS: usize = 7600;
const MAX_RULES: usize = 3;
const MIN_TERM: usize = 3;
const DEFINITION_SCORE: usize = 1000;
const PATH_EXACT_SCORE: usize = 900;
const STEM_SCORE: usize = 300;
const SIG_HIT_CAP: usize = 36;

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

fn symbol_token(target: &str) -> Option<String> {
    let trimmed = target.trim().trim_end_matches("()").trim_end_matches(')');
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.chars().any(char::is_whitespace)
    {
        return None;
    }
    let tail = trimmed.rsplit("::").next().unwrap_or(trimmed);
    if tail.is_empty()
        || tail.contains('.')
        || !tail
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return None;
    }
    Some(tail.to_lowercase())
}

fn path_stem(path: &str) -> &str {
    let base = path.rsplit('/').next().unwrap_or(path);
    base.strip_suffix(".rs")
        .or_else(|| base.strip_suffix(".bplus"))
        .unwrap_or(base)
}

fn definition_hits(entry: &TreeEntry, symbol: &str) -> usize {
    entry
        .signatures
        .iter()
        .filter(|signature| {
            signature_symbol(signature).is_some_and(|name| name.eq_ignore_ascii_case(symbol))
        })
        .count()
}

fn score_entry(entry: &TreeEntry, target: &str) -> usize {
    let lower = target.trim().to_lowercase();
    let path = entry.path.to_lowercase();
    if path == lower {
        return PATH_EXACT_SCORE;
    }
    let symbol = symbol_token(target);
    let needle = symbol.as_deref().unwrap_or(lower.as_str());
    let mut score = 0_usize;
    if let Some(name) = symbol.as_deref() {
        let defs = definition_hits(entry, name);
        if defs > 0 {
            score += DEFINITION_SCORE + defs * 10;
        } else if path_stem(&path) == name {
            score += STEM_SCORE;
        }
    }
    if needle.chars().count() >= 3 && path.contains(needle) {
        score += 20;
    }
    let mut sig_hits = 0_usize;
    for signature in &entry.signatures {
        if needle.chars().count() >= 3 && signature.to_lowercase().contains(needle) {
            sig_hits += 1;
        }
    }
    score += (sig_hits * 6).min(SIG_HIT_CAP);
    if needle.chars().count() >= 3 && entry.imports.to_lowercase().contains(needle) {
        score += 8;
    }
    if needle.chars().count() >= 3 && entry.calls.to_lowercase().contains(needle) {
        score += 4;
    }
    if needle.chars().count() >= 3 && entry.called_by.to_lowercase().contains(needle) {
        score += 2;
    }
    score
}

fn primary_entry(entries: &[TreeEntry], target: &str) -> Option<usize> {
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| (index, score_entry(entry, target)))
        .filter(|(_, score)| *score > 0)
        .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(&left.0)))
        .map(|(index, _)| index)
}

fn score_rule(terms: &[String], title: &str, body: &str) -> usize {
    let lowered = format!("{title} {body}").to_lowercase();
    terms
        .iter()
        .filter(|term| lowered.contains(term.as_str()))
        .count()
}

fn append_rules(out: &mut String, vault: &Vault, target: &str, layers: u8, limit: usize) {
    let terms: Vec<String> = occurrences(target)
        .into_iter()
        .filter(|term| term.chars().count() >= MIN_TERM)
        .collect();
    let mut ranked: Vec<(usize, &crate::model::Node)> = vault
        .nodes
        .iter()
        .filter(|node| {
            !node.id.starts_with("tree-project-")
                && !node.id.starts_with("pipeline-")
                && !node.id.starts_with("src-")
                && !node.id.starts_with("mem-")
                && allows(node.layer, layers)
        })
        .filter_map(|node| {
            let score = score_rule(&terms, &node.title, &node.body);
            (score > 0).then_some((score, node))
        })
        .collect();
    ranked.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| right.1.layer.cmp(&left.1.layer))
            .then_with(|| left.1.id.cmp(&right.1.id))
    });
    for (_, node) in ranked.into_iter().take(MAX_RULES) {
        let body = node.body.replace('\n', " ");
        append_line(
            out,
            &format!(
                "rule [L{}] {}: {}",
                node.layer,
                node.title,
                clip_chars(&body, 320)
            ),
            limit,
        );
    }
}

fn append_traces(out: &mut String, vault: &Vault, target: &str, limit: usize) {
    for hit in find_trace_hits(vault, target, 2) {
        append_line(
            out,
            &format!("TRACE: {}", clip_chars(&hit.line, 300)),
            limit,
        );
        for sig in hit.sigs.iter().take(2) {
            append_line(out, &format!("  {}", clip_chars(sig, 200)), limit);
        }
    }
}

pub fn context(vault: &Vault, target: &str, limit_chars: usize) -> String {
    context_impl(vault, target, limit_chars, None)
}

pub fn context_in_root(root: &Path, vault: &Vault, target: &str, limit_chars: usize) -> String {
    context_impl(vault, target, limit_chars, Some(root))
}

fn context_impl(
    vault: &Vault,
    target: &str,
    limit_chars: usize,
    root: Option<&Path>,
) -> String {
    let limit = limit_chars.clamp(600, 8000);
    let raw = target.trim();
    if raw.is_empty() {
        return "context target must not be empty".to_owned();
    }
    let (trimmed, target_line) = split_target_line(raw);
    let all = entries(vault);
    let effective = symbol_token(trimmed).unwrap_or_else(|| trimmed.to_owned());
    let layers = effective_layers(CORE_LAYERS, trimmed);
    let mut out = format!("# CONTEXT {raw}\n");
    let mut matched_node = false;
    if let Some(index) = primary_entry(&all, trimmed) {
        if let Some(entry) = all.get(index) {
            let source = root.map_or_else(Vec::new, |dir| read_source_lines(dir, &entry.path));
            let lined = target_line.is_some_and(|line| {
                append_line_target(&mut out, entry, line, &source, limit)
            });
            if !lined {
                append_primary(&mut out, entry, &effective, limit, &source);
            }
            append_neighbors(&mut out, entry, limit);
            append_callees(&mut out, entry, &all, limit);
            append_callers(&mut out, entry, &all, limit);
            append_alternatives(&mut out, index, &effective, &all, limit);
        }
    } else if append_node_target(&mut out, vault, trimmed, layers, limit, root, &all) {
        matched_node = true;
    } else {
        append_line(&mut out, "TARGET not found in tree index", limit);
    }
    if !matched_node {
        append_traces(&mut out, vault, trimmed, limit);
        append_rules(&mut out, vault, trimmed, layers, limit);
    }
    clip_chars(&out, limit)
}

pub fn default_context_limit() -> usize {
    DEFAULT_CONTEXT_CHARS
}
