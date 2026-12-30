use crate::callscan::{fn_name_from_signature, parse_calls_text, signature_start};
use crate::ctxcode::append_line;
use crate::text::clip_chars;
use crate::tree::TreeEntry;
use std::collections::BTreeSet;

const MAX_NEIGHBORS: usize = 6;

fn signature_for(entry: &TreeEntry, name: &str) -> Option<String> {
    for signature in &entry.signatures {
        if fn_name_from_signature(signature).as_deref() == Some(name) {
            let line = signature_start(signature).unwrap_or(0);
            return Some(format!("{}:{line} {signature}", entry.path));
        }
    }
    entry
        .signatures
        .iter()
        .find(|signature| signature.contains(name))
        .map(|signature| format!("{} {signature}", entry.path))
}

fn caller_pairs(called_by: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for item in called_by.split(';') {
        let Some((_, location)) = item.rsplit_once('@') else {
            continue;
        };
        let Some((path, line)) = location.rsplit_once(':') else {
            continue;
        };
        let Ok(line) = line.parse::<usize>() else {
            continue;
        };
        if !path.is_empty() {
            out.push((path.to_owned(), line));
        }
    }
    out
}

pub fn append_neighbors(out: &mut String, entry: &TreeEntry, limit: usize) {
    if !entry.calls.is_empty() {
        append_line(
            out,
            &format!("calls: {}", clip_chars(&entry.calls, 420)),
            limit,
        );
    }
    if !entry.called_by.is_empty() {
        append_line(
            out,
            &format!("called_by: {}", clip_chars(&entry.called_by, 320)),
            limit,
        );
    }
}

pub fn append_callees(out: &mut String, entry: &TreeEntry, entries: &[TreeEntry], limit: usize) {
    let mut seen = BTreeSet::new();
    let mut added = 0_usize;
    for span in parse_calls_text(&entry.calls) {
        for callee in span.calls {
            if added >= MAX_NEIGHBORS || !seen.insert(callee.clone()) {
                continue;
            }
            let found = entries
                .iter()
                .find_map(|candidate| signature_for(candidate, &callee));
            if let Some(signature) = found {
                append_line(out, &format!("callee: {signature}"), limit);
                added += 1;
            }
        }
    }
}

pub fn append_callers(out: &mut String, entry: &TreeEntry, entries: &[TreeEntry], limit: usize) {
    for (path, line) in caller_pairs(&entry.called_by)
        .into_iter()
        .take(MAX_NEIGHBORS)
    {
        let Some(candidate) = entries.iter().find(|item| item.path == path) else {
            append_line(out, &format!("caller: {path}:{line}"), limit);
            continue;
        };
        let signature = candidate
            .signatures
            .iter()
            .find(|signature| signature.contains(&format!("L{line}..")))
            .cloned();
        match signature {
            Some(signature) => {
                append_line(out, &format!("caller: {path}:{line} {signature}"), limit);
            }
            None => append_line(out, &format!("caller: {path}:{line}"), limit),
        }
    }
}

pub fn append_alternatives(
    out: &mut String,
    primary_index: usize,
    symbol: &str,
    entries: &[TreeEntry],
    limit: usize,
) {
    if symbol.chars().count() < 3 {
        return;
    }
    let mut shown = 0_usize;
    for (index, entry) in entries.iter().enumerate() {
        if index == primary_index || shown >= 3 {
            continue;
        }
        let hit = entry.signatures.iter().find(|signature| {
            fn_name_from_signature(signature)
                .is_some_and(|name| name.eq_ignore_ascii_case(symbol))
        });
        if let Some(signature) = hit {
            append_line(
                out,
                &format!("also: {} {}", entry.path, clip_chars(signature, 160)),
                limit,
            );
            shown += 1;
        }
    }
}
