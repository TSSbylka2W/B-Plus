use crate::compiler_map::self_map_nodes;
use crate::docs::doc_nodes;
use crate::knowledge::builtin_vault;
use crate::layout_map::layout_passport_node;
use crate::model::{MAX_NODES, Node, Vault};
use crate::ops_matrix::ops_matrix_node;
use crate::pipeline::pipeline_nodes;
use crate::primitives::corpus_primitive_nodes;
use crate::strict::strict_nodes;
use crate::tree::tree_nodes;
use crate::workspace::{default_index_path, load_index, scan_workspace_with_limit};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

pub const MEMORY_RESERVE: usize = 16;

pub fn is_memory_node(node: &Node) -> bool {
    node.id.starts_with("mem-")
}

pub fn assemble_vault(root: &Path, preserved: &[Node]) -> Vault {
    let mut vault = builtin_vault();
    for node in corpus_primitive_nodes(root) {
        let _ = vault.insert(node);
    }
    for node in strict_nodes(root) {
        let _ = vault.insert(node);
    }
    for node in doc_nodes(root) {
        let _ = vault.insert(node);
    }
    for node in pipeline_nodes(root) {
        let _ = vault.insert(node);
    }
    for node in self_map_nodes(root) {
        let _ = vault.insert(node);
    }
    if let Some(node) = layout_passport_node(root) {
        let _ = vault.insert(node);
    }
    if let Some(node) = ops_matrix_node(root) {
        let _ = vault.insert(node);
    }
    let mut memory_count = 0_usize;
    for node in preserved {
        if is_memory_node(node) {
            if !crate::note_gate::note_is_fresh(root, &vault, node) {
                continue;
            }
            memory_count += 1;
        }
        let _ = vault.insert(node.clone());
    }
    let tree = tree_nodes(root);
    let non_memory_cap = MAX_NODES.saturating_sub(MEMORY_RESERVE);
    let total_cap = memory_count.saturating_add(non_memory_cap).min(MAX_NODES);
    let tree_reserve = tree.len().min(total_cap.saturating_sub(vault.nodes.len()));
    let scan_limit = total_cap.saturating_sub(tree_reserve);
    let _ = scan_workspace_with_limit(root, &mut vault, scan_limit);
    for node in tree {
        if vault.nodes.len() >= total_cap {
            break;
        }
        let _ = vault.insert(node);
    }
    vault
}

pub fn write_index_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create `{}`: {error}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("idx.tmp-{}", std::process::id()));
    fs::write(&tmp, bytes).map_err(|error| format!("cannot write `{}`: {error}", tmp.display()))?;
    let mut last = String::new();
    for attempt in 0..6 {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(error) => {
                last = error.to_string();
                if attempt < 5 {
                    thread::sleep(Duration::from_millis(40));
                }
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(format!("cannot replace `{}`: {last}", path.display()))
}

pub fn sync_workspace(root: &Path) -> Result<(PathBuf, usize), String> {
    let preserved: Vec<Node> = load_index(root)
        .map_or_default(|vault| vault.nodes.into_iter().filter(is_memory_node).collect());
    let vault = assemble_vault(root, &preserved);
    let path = default_index_path(root);
    write_index_file(&path, &vault.to_bytes())?;
    crate::incremental::write_manifest(root, vault.nodes.len())?;
    Ok((path, vault.nodes.len()))
}

pub fn sync_tree(root: &Path) -> Result<(PathBuf, usize), String> {
    sync_workspace(root)
}

pub fn sync_if_stale(root: &Path) -> Result<(PathBuf, usize), String> {
    crate::incremental::sync_if_stale(root)
}

pub fn workspace_root(start: &Path) -> Option<PathBuf> {
    for ancestor in start.ancestors() {
        if ancestor.join("crates").is_dir() && ancestor.join("std").is_dir() {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{sync_workspace, write_index_file};
    use crate::model::{Node, Vault};
    use crate::workspace::load_index;
    use std::fs;

    #[test]
    fn write_index_file_replaces_existing_content() {
        let root = std::env::temp_dir().join(format!("bpc-index-write-{}", std::process::id()));
        let path = root.join(".bpc").join("vault.idx");
        assert!(write_index_file(&path, b"first").is_ok());
        assert!(write_index_file(&path, b"second").is_ok());
        assert_eq!(fs::read(&path).unwrap_or_default(), b"second");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sync_preserves_memory_nodes_and_metadata() {
        let root = std::env::temp_dir().join(format!("bpc-sync-test-{}", std::process::id()));
        let _ = fs::create_dir_all(root.join(".bpc"));
        let mut vault = Vault::new();
        let mut fact = Node::new("mem-abc", 3, "Fact", &["memory", "mem7d"], "addr == 0");
        fact.hits = 4;
        fact.stamp = 123;
        let _ = vault.insert(fact);
        let _ = fs::write(root.join(".bpc").join("vault.idx"), vault.to_bytes());
        let synced = sync_workspace(&root);
        assert!(synced.is_ok());
        let loaded = load_index(&root);
        assert!(loaded.is_ok());
        if let Ok(restored) = loaded {
            let fact = restored.nodes.iter().find(|node| node.id == "mem-abc");
            assert!(fact.is_some());
            if let Some(node) = fact {
                assert_eq!(node.hits, 4);
                assert_eq!(node.stamp, 123);
            }
        }
        let _ = fs::remove_dir_all(&root);
    }
}
