use crate::callscan::{CallSpan, extract_fn_calls};
use crate::graph::{FileCalls, called_by, format_calls};
use crate::imports::extract_imports;
use crate::model::Node;
use crate::sigscan::extract_signature_spans;
use crate::text::clip_chars;
use crate::treebody::{BODIES_MARKER, decode_bodies, encode_bodies, extract_bodies};
use std::fs;
use std::path::{Path, PathBuf};

const TREE_CHUNK_CHARS: usize = 180_000;
const SKIP_DIRS: [&str; 5] = ["target", ".git", "node_modules", ".bpc", "fuzz"];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreeEntry {
    pub path: String,
    pub lines: usize,
    pub imports: String,
    pub signatures: Vec<String>,
    pub bodies: Vec<String>,
    pub calls: String,
    pub called_by: String,
}

struct RawEntry {
    path: String,
    lines: usize,
    imports: String,
    signatures: Vec<String>,
    bodies: Vec<String>,
    spans: Vec<CallSpan>,
}

fn collect_files(directory: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .map_or_default(|value| value.to_string_lossy().into_owned());
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                continue;
            }
            collect_files(&path, extension, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some(extension) {
            out.push(path);
        }
    }
}

pub fn source_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_files(&root.join("crates"), "rs", &mut files);
    collect_files(&root.join("std"), "bplus", &mut files);
    files
}

fn raw_entry_with_path(rel_text: &str, source: &str) -> RawEntry {
    let imports = extract_imports(source);
    let imports_text = if imports.is_empty() {
        "-".to_owned()
    } else {
        clip_chars(&imports.join(" "), 180)
    };
    let lines: Vec<&str> = source.lines().collect();
    let spans = extract_signature_spans(source);
    let signatures = spans
        .iter()
        .map(|span| format!("L{}..{} {}", span.start, span.end, span.text))
        .collect();
    let bodies = extract_bodies(&lines, &spans);
    RawEntry {
        path: rel_text.to_owned(),
        lines: lines.len(),
        imports: imports_text,
        signatures,
        bodies,
        spans: extract_fn_calls(source),
    }
}

pub fn entry_from_source(rel_text: &str, source: &str) -> TreeEntry {
    let raw = raw_entry_with_path(rel_text, source);
    TreeEntry {
        path: raw.path,
        lines: raw.lines,
        imports: if raw.imports == "-" {
            String::new()
        } else {
            raw.imports
        },
        signatures: raw.signatures,
        bodies: raw.bodies,
        calls: format_calls(&raw.spans),
        called_by: String::new(),
    }
}

pub fn parse_tree_entry(line: &str) -> Option<TreeEntry> {
    let stripped = line.trim();
    let open = stripped.find(" [lines=")?;
    let close = stripped.get(open..)?.find(']')? + open;
    let path = stripped.get(..open)?.trim().to_owned();
    let lines = stripped.get(open + 8..close)?.parse::<usize>().ok()?;
    let rest = stripped.get(close + 1..)?.trim_start();
    let after_imports = rest.strip_prefix("imports: ")?;
    let (imports_raw, after_sigs) = after_imports.split_once(" sigs: ")?;
    let (head, bodies_raw) = after_sigs
        .find(BODIES_MARKER)
        .map_or((after_sigs, ""), |position| {
            (
                after_sigs.get(..position).unwrap_or(after_sigs),
                after_sigs
                    .get(position + BODIES_MARKER.len()..)
                    .unwrap_or(""),
            )
        });
    let mut sigs_raw = head;
    let mut calls = "";
    let mut called_by = "";
    if let Some(position) = head.find(" calls: ") {
        sigs_raw = head.get(..position).unwrap_or(head);
        let tail = head.get(position + 8..).unwrap_or("");
        if let Some(split) = tail.find(" called_by: ") {
            calls = tail.get(..split).unwrap_or("");
            called_by = tail.get(split + 12..).unwrap_or("");
        } else {
            calls = tail;
        }
    } else if let Some(position) = head.find(" called_by: ") {
        sigs_raw = head.get(..position).unwrap_or(head);
        called_by = head.get(position + 12..).unwrap_or("");
    }
    let imports = if imports_raw.trim() == "-" {
        String::new()
    } else {
        imports_raw.trim().to_owned()
    };
    let signatures: Vec<String> = if sigs_raw.trim() == "-" {
        Vec::new()
    } else {
        sigs_raw
            .split(" ;; ")
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect()
    };
    let bodies = decode_bodies(bodies_raw.trim(), signatures.len());
    Some(TreeEntry {
        path,
        lines,
        imports,
        signatures,
        bodies,
        calls: calls.trim().to_owned(),
        called_by: called_by.trim().to_owned(),
    })
}

pub fn parse_tree_header(line: &str) -> Option<TreeEntry> {
    let trimmed = line.trim();
    let header = trimmed.find(BODIES_MARKER).map_or(trimmed, |position| {
        trimmed.get(..position).unwrap_or(trimmed)
    });
    parse_tree_entry(header)
}

fn format_entry(entry: &TreeEntry, include_bodies: bool) -> String {
    let sigs = if entry.signatures.is_empty() {
        "-".to_owned()
    } else {
        entry.signatures.join(" ;; ")
    };
    let imports = if entry.imports.is_empty() {
        "-"
    } else {
        entry.imports.as_str()
    };
    let mut text = format!(
        "{} [lines={}] imports: {} sigs: {}",
        entry.path, entry.lines, imports, sigs
    );
    if !entry.calls.is_empty() {
        text.push_str(" calls: ");
        text.push_str(&entry.calls);
    }
    if !entry.called_by.is_empty() {
        text.push_str(" called_by: ");
        text.push_str(&entry.called_by);
    }
    if include_bodies {
        let encoded = encode_bodies(&entry.bodies);
        if !encoded.is_empty() {
            text.push_str(BODIES_MARKER);
            text.push_str(&encoded);
        }
    }
    text
}

pub fn format_tree_entry(entry: &TreeEntry) -> String {
    format_entry(entry, true)
}

pub fn format_tree_entry_compact(entry: &TreeEntry) -> String {
    format_entry(entry, false)
}

fn emit_chunks(entries: &[String]) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut body = String::new();
    let mut chunk = 1_usize;
    for entry in entries {
        if !body.is_empty() && body.chars().count() + entry.chars().count() + 1 > TREE_CHUNK_CHARS {
            nodes.push(make_node(chunk, &body));
            body.clear();
            chunk += 1;
        }
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(entry);
    }
    if !body.is_empty() {
        nodes.push(make_node(chunk, &body));
    }
    nodes
}

fn make_node(chunk: usize, body: &str) -> Node {
    let id = format!("tree-project-{chunk}");
    let title = format!("Project tree #{chunk}");
    let tags = ["tree", "autosync", "project", "source-map"];
    Node::new(&id, 4, &title, &tags, body)
}

pub fn nodes_from_entries(entries: &[String]) -> Vec<Node> {
    emit_chunks(entries)
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tree_tests;
mod tree_ext1;
pub use self::tree_ext1::*;
