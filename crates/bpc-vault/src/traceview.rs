use crate::model::Vault;
use crate::store::VaultRef;
use crate::text::clip_chars;
use crate::tree::{TreeEntry, parse_tree_entry};
use std::collections::{BTreeMap, BTreeSet};

const MAX_TRACE_HITS: usize = 3;
const MAX_TRACE_LINE_CHARS: usize = 300;
const MAX_SIGNATURE_CHARS: usize = 140;

pub struct TraceHit {
    pub node_id: String,
    pub line: String,
    pub paths: Vec<String>,
    pub sigs: Vec<String>,
}

fn exact_identifiers(raw: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut current = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            current.push(ch.to_ascii_lowercase());
        } else if !current.is_empty() {
            if current.chars().count() >= 2 {
                out.insert(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
    }
    if current.chars().count() >= 2 {
        out.insert(current);
    }
    out
}

fn variant_of(line: &str) -> Option<&str> {
    let (head, _) = line.split_once(" -> ")?;
    let (_, variant) = head.rsplit_once("::")?;
    let trimmed = variant.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn hop_parts(hop: &str) -> Option<(&str, usize)> {
    let (path, line) = hop.trim().rsplit_once(':')?;
    Some((path, line.parse::<usize>().ok()?))
}

fn canonical_path(short: &str) -> String {
    match short.split_once('/') {
        Some((layer, rest)) => format!("crates/bpc-{layer}/src/{rest}"),
        None => short.to_owned(),
    }
}

fn signatures_at(entries: &BTreeMap<String, TreeEntry>, path: &str, line: usize) -> Option<String> {
    let entry = entries.get(path)?;
    let mut best: Option<(usize, &str)> = None;
    for signature in &entry.signatures {
        let Some(rest) = signature.strip_prefix('L') else {
            continue;
        };
        let Some((range, _)) = rest.split_once(' ') else {
            continue;
        };
        let Some((start, end)) = range.split_once("..") else {
            continue;
        };
        let (Ok(start), Ok(end)) = (start.parse::<usize>(), end.parse::<usize>()) else {
            continue;
        };
        if line >= start && line <= end {
            let width = end.saturating_sub(start);
            if best.is_none_or(|(top, _)| width < top) {
                best = Some((width, signature));
            }
        }
    }
    best.map(|(_, signature)| clip_chars(signature, MAX_SIGNATURE_CHARS))
}

fn tree_entries(pairs: &[(&str, &str)]) -> BTreeMap<String, TreeEntry> {
    let mut entries = BTreeMap::new();
    for (id, body) in pairs {
        if !id.starts_with("tree-project-") {
            continue;
        }
        for line in body.lines() {
            if let Some(entry) = parse_tree_entry(line) {
                entries.insert(entry.path.clone(), entry);
            }
        }
    }
    entries
}

fn hits_from(pairs: &[(&str, &str)], raw_query: &str, max_hits: usize) -> Vec<TraceHit> {
    let identifiers = exact_identifiers(raw_query);
    if identifiers.is_empty() {
        return Vec::new();
    }
    let limit = max_hits.clamp(1, MAX_TRACE_HITS);
    let mut matched: Vec<(&str, &str)> = Vec::new();
    for (id, body) in pairs {
        if !id.starts_with("pipeline-") {
            continue;
        }
        for line in body.lines() {
            let Some(variant) = variant_of(line) else {
                continue;
            };
            if identifiers.contains(&variant.to_ascii_lowercase()) {
                matched.push((id, line));
                if matched.len() >= limit {
                    break;
                }
            }
        }
        if matched.len() >= limit {
            break;
        }
    }
    if matched.is_empty() {
        return Vec::new();
    }
    let entries = tree_entries(pairs);
    let mut out = Vec::new();
    for (node_id, raw_line) in matched {
        let mut paths = Vec::new();
        let mut sigs = Vec::new();
        for hop in raw_line.split(" -> ").skip(1) {
            let Some((short, line_number)) = hop_parts(hop) else {
                continue;
            };
            let canonical = canonical_path(short);
            paths.push(canonical.clone());
            if let Some(signature) = signatures_at(&entries, &canonical, line_number) {
                sigs.push(format!("{short}:{line_number} {signature}"));
            }
        }
        out.push(TraceHit {
            node_id: node_id.to_owned(),
            line: clip_chars(raw_line, MAX_TRACE_LINE_CHARS),
            paths,
            sigs,
        });
    }
    out
}

pub fn find_trace_hits(vault: &Vault, raw_query: &str, max_hits: usize) -> Vec<TraceHit> {
    let pairs: Vec<(&str, &str)> = vault
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node.body.as_str()))
        .collect();
    hits_from(&pairs, raw_query, max_hits)
}

pub fn find_trace_hits_ref(view: &VaultRef<'_>, raw_query: &str, max_hits: usize) -> Vec<TraceHit> {
    let pairs: Vec<(&str, &str)> = view.nodes.iter().map(|node| (node.id, node.body)).collect();
    hits_from(&pairs, raw_query, max_hits)
}
