use super::{collect_slice, layer_axis, update_after_reward};
use crate::verify_pool_types::{CodeLanguage, REWARD_SUCCESS_MILLI};
use bpc_vault::{Node, Vault};
use std::fs;

#[test]
fn layers_map_to_seven_axes() {
    assert_eq!(layer_axis(1), 0);
    assert_eq!(layer_axis(7), 6);
    assert_eq!(layer_axis(0), 0);
    assert_eq!(layer_axis(99), 6);
}

#[test]
fn slice_collects_l1_l2_l3_l6_and_encodes_axes() {
    let mut vault = Vault::new();
    let _ = vault.insert(Node::new(
        "t1",
        1,
        "fn add",
        &["source"],
        "fn add(left: i64, right: i64) -> i64",
    ));
    let _ = vault.insert(Node::new("t2", 2, "E0546", &["rule"], "rule add"));
    let _ = vault.insert(Node::new("t3", 3, "use std", &["import"], "use add"));
    let _ = vault.insert(Node::new("t6", 6, "test add", &["test"], "add example"));
    let slice = collect_slice(&vault, "add", "add");
    assert_eq!(slice.signatures.len(), 1);
    assert_eq!(slice.rules.len(), 1);
    assert_eq!(slice.imports.len(), 1);
    assert_eq!(slice.patterns.len(), 1);
    assert!(slice.context.contains("L1"));
    assert_eq!(slice.axes.len(), 7);
    assert!(
        slice
            .axes
            .iter()
            .any(|axis| axis.iter().any(|word| *word != 0))
    );
}

#[test]
fn successful_reward_updates_vault_graph() {
    let root = std::env::temp_dir().join(format!("bpc-vault-bridge-{}", std::process::id()));
    let _ = fs::create_dir_all(root.join(".bpc"));
    let update = update_after_reward(
        &root,
        "src/calc.bplus",
        CodeLanguage::BPlus,
        "use std/string\nfn calc(value: i64) -> i64 { return value }\n",
        REWARD_SUCCESS_MILLI,
    )
    .expect("update vault");
    assert!(update.applied);
    assert!(update.inserted >= 3);
    let negative =
        update_after_reward(&root, "src/bad.bplus", CodeLanguage::BPlus, "fn bad(", -500)
            .expect("skip update");
    assert!(!negative.applied);
    let _ = fs::remove_dir_all(&root);
}
