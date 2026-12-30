use crate::callscan::{CallSpan, fn_name_from_signature, parse_calls_text, signature_start};
use crate::text::clip_chars;
use crate::tree::TreeEntry;
use std::collections::{BTreeMap, BTreeSet};

pub struct FileCalls {
    pub path: String,
    pub spans: Vec<CallSpan>,
}

const MAX_CALLERS: usize = 6;
const MAX_TEXT: usize = 360;
const MAX_SPAN_CALLS: usize = 150;
const MAX_CALLER_TEXT: usize = 200;

pub fn format_calls(spans: &[CallSpan]) -> String {
    let mut parts = Vec::new();
    for span in spans {
        if span.calls.is_empty() {
            continue;
        }
        let list = if span.sites.is_empty() {
            span.calls.join(",")
        } else {
            span.sites
                .iter()
                .map(|(name, line)| format!("{name}@{line}"))
                .collect::<Vec<_>>()
                .join(",")
        };
        parts.push(format!(
            "{}@{}>{}",
            span.name,
            span.line,
            clip_chars(&list, MAX_SPAN_CALLS)
        ));
    }
    clip_chars(&parts.join(";"), MAX_TEXT)
}

fn entry_spans(entry: &TreeEntry) -> Vec<CallSpan> {
    let mut spans = parse_calls_text(&entry.calls);
    for signature in &entry.signatures {
        let Some(name) = fn_name_from_signature(signature) else {
            continue;
        };
        let Some(line) = signature_start(signature) else {
            continue;
        };
        if !spans
            .iter()
            .any(|span| span.name == name && span.line == line)
        {
            spans.push(CallSpan {
                name,
                line,
                calls: Vec::new(),
                sites: Vec::new(),
            });
        }
    }
    spans
}

pub fn called_by(files: &[FileCalls]) -> BTreeMap<String, String> {
    let mut defined: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for file in files {
        for span in &file.spans {
            defined
                .entry(span.name.as_str())
                .or_default()
                .insert(file.path.as_str());
        }
    }
    let mut out: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for file in files {
        for span in &file.spans {
            for callee in &span.calls {
                let Some(owners) = defined.get(callee.as_str()) else {
                    continue;
                };
                for owner in owners {
                    if *owner == file.path {
                        continue;
                    }
                    let site = span
                        .sites
                        .iter()
                        .find(|(name, _)| name == callee)
                        .map_or(span.line, |(_, line)| *line);
                    let item = format!("{callee}@{}:{site}", file.path);
                    let list = out.entry((*owner).to_owned()).or_default();
                    if !list.iter().any(|(name, _)| name == &item) {
                        list.push((item, callee.clone()));
                    }
                }
            }
        }
    }
    out.into_iter()
        .map(|(path, mut list)| {
            list.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
            let text = list
                .into_iter()
                .take(MAX_CALLERS)
                .map(|(item, _)| item)
                .collect::<Vec<_>>()
                .join(";");
            (path, clip_chars(&text, MAX_CALLER_TEXT))
        })
        .collect()
}

pub fn called_by_entries(entries: &BTreeMap<String, TreeEntry>) -> BTreeMap<String, String> {
    let files: Vec<FileCalls> = entries
        .values()
        .map(|entry| FileCalls {
            path: entry.path.clone(),
            spans: entry_spans(entry),
        })
        .collect();
    called_by(&files)
}
