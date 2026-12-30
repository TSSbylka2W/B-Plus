use crate::graph::called_by_entries;
use crate::manifest::{
    Manifest, Stamp, changed_paths, collect_files, read_manifest, save_manifest,
};
use crate::model::{Node, Vault};
use crate::text::clip_chars;
use crate::tree::{
    entry_from_source, format_tree_entry, format_tree_entry_compact, nodes_from_entries,
    parse_tree_entry,
};
use crate::workspace::{
    default_index_path, load_index, node_id, source_body, workspace_layer,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub use crate::manifest::write_manifest;

fn has_extension(path: &str, extension: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
}

fn is_tree_path(path: &str) -> bool {
    (path.starts_with("crates/") && has_extension(path, "rs"))
        || (path.starts_with("std/") && has_extension(path, "bplus"))
}

fn is_compiler_source(path: &str) -> bool {
    path.starts_with("crates/bpc-") && has_extension(path, "rs")
}

fn trailing_tree_start(vault: &Vault) -> usize {
    let mut start = vault.nodes.len();
    while start > 0 {
        let is_tree = vault
            .nodes
            .get(start - 1)
            .is_some_and(|node| node.id.starts_with("tree-project-"));
        if !is_tree {
            break;
        }
        start -= 1;
    }
    start
}

fn strict_needs_rebuild(vault: &Vault, root: &Path, changed: &[&String]) -> bool {
    for path in changed {
        if !has_extension(path, "rs") {
            continue;
        }
        if path.starts_with("crates/bpc-strict/") {
            return true;
        }
        let source = fs::read_to_string(root.join(path)).unwrap_or_default();
        if source.contains("\"E0") {
            return true;
        }
        if vault
            .nodes
            .iter()
            .any(|node| node.id.starts_with("strict-") && node.body.contains(path.as_str()))
        {
            return true;
        }
    }
    false
}

fn bplus_node(root: &Path, rel: &str, source: &str) -> Node {
    let full = root.join(rel);
    let id = node_id(&full, root);
    let entry = entry_from_source(rel, source);
    let body = clip_chars(&format_tree_entry_compact(&entry), 620);
    let title = Path::new(rel).to_string_lossy().into_owned();
    let tags = ["source", "bplus", "project"];
    Node::new(&id, workspace_layer(rel), &title, &tags, &body)
}

fn apply_workspace_updates(
    root: &Path,
    vault: &mut Vault,
    current: &BTreeMap<String, Stamp>,
    changed: &[&String],
) -> Option<bool> {
    let mut mutated = false;
    for path in changed {
        if !has_extension(path, "bplus") {
            continue;
        }
        let full = root.join(path);
        let id = node_id(&full, root);
        let existing = vault.nodes.iter().position(|node| node.id == id);
        if current.contains_key(*path) {
            let source = fs::read_to_string(&full).ok()?;
            if let Some(index) = existing {
                let mut node = vault.nodes.get(index)?.clone();
                node.body = source_body(Path::new(path), &source);
                if !vault.replace_node(index, node) {
                    return None;
                }
            } else {
                let node = bplus_node(root, path, &source);
                if !vault.insert(node) {
                    return None;
                }
                mutated = true;
            }
        } else if let Some(index) = existing {
            let _ = vault.remove_node(index);
            mutated = true;
        }
    }
    Some(mutated)
}

fn apply_tree_updates(
    root: &Path,
    vault: &mut Vault,
    current: &BTreeMap<String, Stamp>,
    changed: &[&String],
) -> Option<()> {
    let tail_start = trailing_tree_start(vault);
    if tail_start >= vault.nodes.len() {
        return None;
    }
    let mut entries = BTreeMap::new();
    for node in vault.nodes.get(tail_start..).unwrap_or(&[]) {
        for line in node.body.lines() {
            if let Some(entry) = parse_tree_entry(line) {
                entries.insert(entry.path.clone(), entry);
            }
        }
    }
    for path in changed {
        if !is_tree_path(path) {
            continue;
        }
        if current.contains_key(*path) {
            let source = fs::read_to_string(root.join(path)).ok()?;
            let entry = entry_from_source(path, &source);
            entries.insert(entry.path.clone(), entry);
        } else {
            entries.remove(*path);
        }
    }
    let graph = called_by_entries(&entries);
    let lines: Vec<String> = entries
        .values()
        .map(|entry| {
            let mut updated = entry.clone();
            updated.called_by = graph.get(&entry.path).cloned().unwrap_or_default();
            format_tree_entry(&updated)
        })
        .collect();
    let nodes = nodes_from_entries(&lines);
    if !vault.replace_tail(tail_start, nodes) {
        return None;
    }
    Some(())
}

fn apply_incremental(
    root: &Path,
    previous: &Manifest,
    current: &BTreeMap<String, Stamp>,
) -> Option<usize> {
    let changed = changed_paths(previous, current);
    if changed.is_empty() {
        return None;
    }
    if changed
        .iter()
        .any(|path| has_extension(path, "md") || is_compiler_source(path))
    {
        return None;
    }
    let mut vault = load_index(root).ok()?;
    if strict_needs_rebuild(&vault, root, &changed) {
        return None;
    }
    let mutated = apply_workspace_updates(root, &mut vault, current, &changed)?;
    if mutated {
        vault.move_tree_to_tail();
    }
    if changed.iter().any(|path| is_tree_path(path)) {
        apply_tree_updates(root, &mut vault, current, &changed)?;
    }
    let path = default_index_path(root);
    crate::sync::write_index_file(&path, &vault.to_bytes()).ok()?;
    Some(vault.nodes.len())
}

pub fn sync_if_stale(root: &Path) -> Result<(PathBuf, usize), String> {
    let index = default_index_path(root);
    let current = collect_files(root);
    let Some(previous) = read_manifest(root) else {
        return crate::sync::sync_workspace(root);
    };
    if !index.is_file() {
        return crate::sync::sync_workspace(root);
    }
    if previous.files == current {
        return Ok((index, previous.nodes));
    }
    if let Some(count) = apply_incremental(root, &previous, &current) {
        save_manifest(root, &current, count)?;
        return Ok((index, count));
    }
    crate::sync::sync_workspace(root)
}
