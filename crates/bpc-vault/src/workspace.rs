use crate::graph::called_by_entries;
use crate::model::{Node, Vault};
use crate::text::clip_chars;
use crate::tree::{TreeEntry, entry_from_source, format_tree_entry_compact};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const SKIP_DIRS: [&str; 7] = [
    "target",
    ".git",
    ".bpc",
    "node_modules",
    "archive",
    "fuzz",
    "dist",
];
const MAX_FILE_BYTES: u64 = 65_536;
const MAX_SCAN_DEPTH: usize = 8;

pub fn default_index_path(root: &Path) -> PathBuf {
    root.join(".bpc").join("vault.idx")
}

pub fn node_id(path: &Path, root: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let mut id = String::from("src-");
    for ch in relative.to_string_lossy().chars() {
        if ch.is_ascii_alphanumeric() {
            id.push(ch.to_ascii_lowercase());
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    id.trim_end_matches('-').to_owned()
}

fn format_body(entry: &TreeEntry) -> String {
    clip_chars(&format_tree_entry_compact(entry), 620)
}

pub fn source_body(relative: &Path, source: &str) -> String {
    let rel = relative.to_string_lossy().replace('\\', "/");
    let entry = entry_from_source(&rel, source);
    format_body(&entry)
}

struct ScanItem {
    id: String,
    title: String,
    layer: u8,
    entry: TreeEntry,
}

pub fn workspace_layer(relative: &str) -> u8 {
    if relative.starts_with("std/") {
        return 1;
    }
    if relative.starts_with("tests/") || relative.contains("/tests/") {
        return 6;
    }
    if relative.starts_with("examples/")
        || relative.starts_with("benchmarks/")
        || relative.starts_with("demo/")
    {
        return 7;
    }
    1
}

fn priority(path: &Path, depth: usize) -> u8 {
    if depth != 0 {
        return 0;
    }
    match path.file_name().and_then(|name| name.to_str()) {
        Some("std") => 0,
        Some("examples") => 1,
        Some("crates") => 2,
        Some("demo") => 3,
        Some("benchmarks") => 4,
        Some("tests") => 5,
        _ => 6,
    }
}

pub fn excluded_dir(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if name != "errors" {
        return false;
    }
    path.parent()
        .and_then(Path::file_name)
        .and_then(|value| value.to_str())
        .is_some_and(|parent| parent == "demo")
}

fn sandbox_path(path: &str) -> bool {
    path.starts_with("examples/")
        || path.starts_with("benchmarks/")
        || path.starts_with("demo/")
}

fn scan_dir(root: &Path, directory: &Path, depth: usize, items: &mut Vec<ScanItem>, limit: usize) {
    if depth > MAX_SCAN_DEPTH || items.len() >= limit {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort_by(|left, right| {
        priority(left, depth)
            .cmp(&priority(right, depth))
            .then_with(|| left.cmp(right))
    });
    for path in paths {
        if items.len() >= limit {
            return;
        }
        let name = path
            .file_name()
            .map_or_default(|value| value.to_string_lossy().into_owned());
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') || excluded_dir(&path) {
                continue;
            }
            scan_dir(root, &path, depth + 1, items, limit);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("bplus") {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let rel_text = relative.to_string_lossy().replace('\\', "/");
        let entry = entry_from_source(&rel_text, &source);
        items.push(ScanItem {
            id: node_id(&path, root),
            title: relative.to_string_lossy().into_owned(),
            layer: workspace_layer(&rel_text),
            entry,
        });
    }
}

pub fn scan_workspace_with_limit(root: &Path, vault: &mut Vault, limit: usize) -> usize {
    let before = vault.nodes.len();
    let remaining_slots = limit.saturating_sub(before);
    let mut items = Vec::new();
    scan_dir(root, root, 0, &mut items, remaining_slots);
    let map: BTreeMap<String, TreeEntry> = items
        .iter()
        .filter(|item| !sandbox_path(&item.entry.path))
        .map(|item| (item.entry.path.clone(), item.entry.clone()))
        .collect();
    let graph = called_by_entries(&map);
    let tags = ["source", "bplus", "project"];
    for mut item in items {
        item.entry.called_by = graph.get(&item.entry.path).cloned().unwrap_or_default();
        let body = format_body(&item.entry);
        let _ = vault.insert(Node::new(&item.id, item.layer, &item.title, &tags, &body));
    }
    vault.nodes.len().saturating_sub(before)
}

pub fn scan_workspace(root: &Path, vault: &mut Vault) -> usize {
    let limit = crate::model::MAX_NODES.saturating_sub(crate::sync::MEMORY_RESERVE);
    scan_workspace_with_limit(root, vault, limit)
}

pub fn build_vault(root: &Path) -> Vault {
    crate::sync::assemble_vault(root, &[])
}

pub fn index_workspace(root: &Path) -> Result<(PathBuf, usize), String> {
    crate::sync::sync_workspace(root)
}

pub fn load_index(root: &Path) -> Result<Vault, String> {
    let path = default_index_path(root);
    let bytes =
        fs::read(&path).map_err(|error| format!("cannot read `{}`: {error}", path.display()))?;
    Vault::from_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::{build_vault, index_workspace, load_index};
    use crate::{QueryOptions, query};
    use std::fs;

    #[test]
    fn index_and_query_roundtrip() {
        let root = std::env::temp_dir().join(format!("bpc-vault-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&root);
        let _ = fs::write(
            root.join("sample.bplus"),
            "pure fn widget_count(value: i64) -> i64 { return value + 1 }\n",
        );
        let indexed = index_workspace(&root);
        assert!(indexed.is_ok());
        if let Ok((path, count)) = indexed {
            assert!(path.exists());
            assert!(count > 30);
        }
        let loaded = load_index(&root);
        assert!(loaded.is_ok());
        if let Ok(vault) = loaded {
            let slice = query(&vault, "widget_count", QueryOptions::default());
            assert!(
                slice.text.contains("widget_count")
                    || slice.selected.iter().any(|id| id.contains("sample")),
                "selected={:?} nodes={} text={}",
                slice.selected,
                vault.nodes.len(),
                slice.text
            );
        }
        let live = build_vault(&root);
        assert_ne!(live.nodes.len(), 0);
        let _ = fs::remove_dir_all(&root);
    }
}
