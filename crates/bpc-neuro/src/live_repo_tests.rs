use crate::live_repo::{backup_sandbox, find_repo_task, rollback_sandbox};
use bpc_vault::{Node, Vault, default_index_path};
use std::fs;

#[test]
fn locates_repo_task_from_vault_index() {
    let root = std::env::temp_dir().join(format!("bpc-live-repo-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create root");
    let mut vault = Vault::new();
    vault.insert(Node::new(
        "mem-repo-task-demo",
        6,
        "Demo multi module task",
        &["repo", "task", "module"],
        "module alpha: alpha_add(a: i64, b: i64) -> i64: return a + b\nmodule beta: beta_inc(a: i64) -> i64: return alpha_add(a, 1) depends on alpha",
    ));
    let path = default_index_path(&root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create vault dir");
    }
    fs::write(&path, vault.to_bytes()).expect("write vault");
    let task = find_repo_task(&root, "repo synth");
    assert_eq!(
        task.map(|item| item.node_id).as_deref(),
        Some("mem-repo-task-demo")
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn skips_nodes_without_explicit_module_lines() {
    let root = std::env::temp_dir().join(format!("bpc-live-repo-skip-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create root");
    let mut vault = Vault::new();
    vault.insert(Node::new(
        "doc-node",
        3,
        "Prose node",
        &["module"],
        "After a failure, store a postmortem with module notes",
    ));
    let path = default_index_path(&root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create vault dir");
    }
    fs::write(&path, vault.to_bytes()).expect("write vault");
    assert!(find_repo_task(&root, "postmortem").is_none());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn restores_sandbox_contents_on_rollback() {
    let root = std::env::temp_dir().join(format!("bpc-live-rollback-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let sandbox = root.join("repo_live");
    let backup = root.join("repo_live_bak");
    fs::create_dir_all(&sandbox).expect("create sandbox");
    fs::write(sandbox.join("marker.txt"), "previous").expect("write marker");
    backup_sandbox(&sandbox, &backup).expect("backup sandbox");
    fs::create_dir_all(&sandbox).expect("recreate sandbox");
    fs::write(sandbox.join("marker.txt"), "broken").expect("write broken marker");
    rollback_sandbox(&sandbox, &backup);
    let restored = fs::read_to_string(sandbox.join("marker.txt")).unwrap_or_default();
    assert_eq!(restored, "previous");
    let _ = fs::remove_dir_all(&root);
}
