use super::{clear_cache, load_index_shared, vault_shared_for};
use crate::model::{Node, Vault};
use std::fs;
use std::time::Instant;

#[test]
fn cached_index_avoids_reparse_and_tracks_file_changes() {
    clear_cache();
    let root = std::env::temp_dir().join(format!("bpc-vault-cache-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    let mut vault = Vault::new();
    let _ = vault.insert(Node::new("cached-1", 1, "cached", &["cache"], "value"));
    let path = root.join(".bpc").join("vault.idx");
    let _ = fs::write(&path, vault.to_bytes());
    let first = load_index_shared(&root).expect("first load");
    let started = Instant::now();
    let second = load_index_shared(&root).expect("second load");
    let elapsed_ms = started.elapsed().as_millis();
    assert!(elapsed_ms < 20, "cached load took {elapsed_ms}ms");
    assert!(std::sync::Arc::ptr_eq(&first, &second));
    let _ = vault.insert(Node::new("cached-2", 1, "cached", &["cache"], "value"));
    let _ = fs::write(&path, vault.to_bytes());
    let changed = load_index_shared(&root).expect("changed load");
    assert_eq!(changed.nodes.len(), 3);
    let fresh_root = root.join("missing");
    let builtin = vault_shared_for(&fresh_root);
    assert_ne!(builtin.nodes.len(), 0);
    let _ = fs::remove_dir_all(&root);
}
