use bpc_vault::{
    Node, QueryOptions, Vault, briefing_with_changes, changed_files, load_index, query,
    sync_if_stale, sync_workspace, unix_now,
};
use std::fs;
use std::time::Duration;

#[test]
fn incremental_reindexes_changed_source_and_preserves_memory() {
    let root = std::env::temp_dir().join(format!("bpc-incremental-test-{}", std::process::id()));
    let crate_dir = root.join("crates").join("demo").join("src");
    let std_dir = root.join("std");
    let _ = fs::create_dir_all(&crate_dir);
    let _ = fs::create_dir_all(&std_dir);
    let lib = crate_dir.join("lib.rs");
    let util = std_dir.join("util.bplus");
    let _ = fs::write(&lib, "pub fn alpha() -> i64 {\n    beta()\n}\n");
    let _ = fs::write(&util, "pure fn helper() -> i64 {\n    alpha()\n}\n");
    assert!(sync_workspace(&root).is_ok());
    let loaded = load_index(&root);
    assert!(loaded.is_ok());
    let before = loaded.map_or(0, |vault| vault.nodes.len());
    let mut vault = Vault::new();
    for node in load_index(&root).map_or_default(|index| index.nodes) {
        let _ = vault.insert(node);
    }
    let mut memory = Node::new("mem-keep", 3, "Keep", &["memory", "mem7d"], "addr == 0");
    memory.hits = 7;
    memory.stamp = 99;
    let _ = vault.insert(memory);
    vault.move_tree_to_tail();
    assert!(fs::write(root.join(".bpc").join("vault.idx"), vault.to_bytes()).is_ok());
    std::thread::sleep(Duration::from_millis(20));
    let _ = fs::write(
        &lib,
        "pub fn alpha() -> i64 {\n    beta()\n}\n\npub fn gamma() -> i64 {\n    7\n}\n",
    );
    let _ = fs::write(
        &util,
        "pure fn helper() -> i64 {\n    alpha() + gamma()\n}\n",
    );
    let first = sync_if_stale(&root);
    assert!(first.is_ok());
    if let Ok((_, count)) = first {
        assert_eq!(count, before + 1);
    }
    let fresh = load_index(&root);
    assert!(fresh.is_ok());
    if let Ok(vault) = fresh {
        let tree = vault
            .nodes
            .iter()
            .find(|node| node.id.starts_with("tree-project-"));
        assert!(tree.is_some());
        if let Some(tree) = tree {
            assert!(tree.body.contains("crates/demo/src/lib.rs [lines=7]"));
            assert!(tree.body.contains("L5..7 pub fn gamma() -> i64"));
            assert!(tree.body.contains("alpha@1>beta@2"));
            assert!(
                tree.body
                    .contains("called_by: alpha@std/util.bplus:2;gamma@std/util.bplus:2")
            );
            assert!(tree.body.contains("helper@1>alpha@2,gamma@2"));
        }
        let kept = vault.nodes.iter().find(|node| node.id == "mem-keep");
        assert!(kept.is_some_and(|node| node.hits == 7 && node.stamp == 99));
        let sliced = query(&vault, "gamma", QueryOptions::default());
        assert!(sliced.text.contains("gamma"));
    }
    let second = sync_if_stale(&root);
    assert!(second.is_ok());
    let _ = unix_now();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn incremental_adds_and_removes_source_files_and_reports_changes() {
    let root = std::env::temp_dir().join(format!("bpc-inc-new-{}", std::process::id()));
    let src = root.join("crates").join("demo").join("src");
    let _ = fs::create_dir_all(&src);
    let _ = fs::write(src.join("lib.rs"), "pub fn alpha() -> i64 {\n    1\n}\n");
    let _ = fs::write(
        src.join("old.rs"),
        "pub fn old_fn() -> i64 {\n    2\n}\n",
    );
    assert!(sync_workspace(&root).is_ok());
    std::thread::sleep(Duration::from_millis(20));
    let _ = fs::remove_file(src.join("old.rs"));
    let _ = fs::write(
        src.join("new.rs"),
        "pub fn fresh() -> i64 {\n    3\n}\n",
    );
    let changes = changed_files(&root);
    assert!(
        changes.iter().any(|item| item == "+crates/demo/src/new.rs"),
        "{changes:?}"
    );
    assert!(
        changes.iter().any(|item| item == "-crates/demo/src/old.rs"),
        "{changes:?}"
    );
    let synced = sync_if_stale(&root);
    assert!(synced.is_ok());
    assert_eq!(changed_files(&root), Vec::<String>::new());
    let vault = load_index(&root);
    assert!(vault.is_ok());
    if let Ok(vault) = vault {
        let tree: String = vault
            .nodes
            .iter()
            .filter(|node| node.id.starts_with("tree-project-"))
            .map(|node| node.body.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(tree.contains("crates/demo/src/new.rs"), "{tree}");
        assert!(tree.contains("fresh"), "{tree}");
        assert!(!tree.contains("old.rs"), "{tree}");
        assert!(!tree.contains("old_fn"), "{tree}");
        let shown = briefing_with_changes(
            &vault,
            "new file",
            1500,
            &["+crates/demo/src/new.rs".to_owned()],
        );
        assert!(shown.contains("CHANGED (1): +crates/demo/src/new.rs"), "{shown}");
    }
    let _ = fs::remove_dir_all(&root);
}
