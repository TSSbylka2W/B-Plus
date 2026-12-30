use crate::bitplane::BitPlane;
use crate::store::VaultRef;
use crate::tree::parse_tree_header;
use std::collections::BTreeSet;

fn push_identifier(out: &mut BTreeSet<String>, raw: &str) {
    let trimmed = raw.trim_matches(|ch: char| ch == '.' || ch == '/' || ch == '\\' || ch == ':');
    if trimmed.chars().count() < 3 {
        return;
    }
    let interesting = trimmed.contains('_')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('.')
        || raw.chars().any(|ch| ch.is_ascii_uppercase());
    if !interesting {
        return;
    }
    let lower = trimmed.to_lowercase();
    out.insert(lower.clone());
    let stem = lower
        .strip_suffix(".rs")
        .or_else(|| lower.strip_suffix(".bplus"))
        .unwrap_or(&lower);
    if stem != lower && !stem.is_empty() {
        out.insert(stem.to_owned());
    }
    if let Some((_, base)) = stem.rsplit_once(['/', '\\'])
        && base.chars().count() >= 3
        && base != stem
    {
        out.insert(base.to_owned());
    }
}

pub fn query_identifiers(query: &str) -> Vec<String> {
    let mut out = BTreeSet::new();
    let mut current = String::new();
    for ch in query.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '/' | '\\' | '.') {
            current.push(ch);
        } else if !current.is_empty() {
            push_identifier(&mut out, &current);
            current.clear();
        }
    }
    if !current.is_empty() {
        push_identifier(&mut out, &current);
    }
    out.into_iter().collect()
}

pub fn tree_hits(view: &VaultRef<'_>, mask: &BitPlane, query: &str) -> Vec<usize> {
    let identifiers = query_identifiers(query);
    if identifiers.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(usize, usize)> = Vec::new();
    for index in mask.iter() {
        let Some(node) = view.nodes.get(index) else {
            continue;
        };
        if !node.id.starts_with("tree-project-") {
            continue;
        }
        let mut score = 0_usize;
        for line in node.body.lines() {
            let Some(entry) = parse_tree_header(line) else {
                continue;
            };
            let path = entry.path.to_lowercase();
            let signatures = entry.signatures.join("\n").to_lowercase();
            for identifier in &identifiers {
                if path.contains(identifier.as_str()) {
                    score += 8;
                }
                if signatures.contains(identifier.as_str()) {
                    score += 3;
                }
            }
        }
        if score > 0 {
            scored.push((score, index));
        }
    }
    scored.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    scored.into_iter().map(|(_, index)| index).collect()
}
