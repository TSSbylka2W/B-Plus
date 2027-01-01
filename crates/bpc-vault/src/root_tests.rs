use crate::{CREATOR_NAME, Node, ROOT_LAYER, ROOT_NODE_ID, Vault, builtin_vault, root_node};

fn sample_node(id: &str) -> Node {
    Node::new(id, 7, "Sample", &["sample"], "sample body")
}

#[test]
fn root_node_is_immutable_l0_with_creator_profile() {
    let root = root_node();
    assert_eq!(root.id, ROOT_NODE_ID);
    assert_eq!(root.layer, ROOT_LAYER);
    assert!(root.immutable);
    assert!(root.body.contains(CREATOR_NAME));
    assert!(root.body.contains("Anastasia"));
    assert!(root.body.contains("BPCSNN02"));
    assert!(root.body.contains("1.07"));
    assert!(root.body.contains("immutable=true"));
}

#[test]
fn builtin_vault_loads_root_first() {
    let vault = builtin_vault();
    let first = vault.nodes.first();
    assert!(first.is_some());
    assert_eq!(first.map(|node| node.id.as_str()), Some(ROOT_NODE_ID));
    assert_eq!(first.map(|node| node.layer), Some(ROOT_LAYER));
    assert!(first.is_some_and(|node| node.immutable));
    assert_eq!(
        vault.root().map(|node| node.id.as_str()),
        Some(ROOT_NODE_ID)
    );
}

#[test]
fn root_cannot_be_removed_updated_replaced_or_shadowed() {
    let mut vault = builtin_vault();
    assert!(vault.remove_node(0).is_none());
    assert!(!vault.update_node(0, sample_node("replacement")));
    assert!(!vault.replace_node(0, sample_node("replacement")));
    assert!(!vault.insert(Node::new(ROOT_NODE_ID, 0, "Root", &[], "fake")));
    assert!(!vault.insert(root_node()));
    assert!(!vault.replace_tail(0, vec![root_node()]));
    assert_eq!(
        vault.nodes.first().map(|node| node.id.as_str()),
        Some(ROOT_NODE_ID)
    );
}

#[test]
fn replace_tail_keeps_root_and_appends_new_nodes() {
    let mut vault = Vault::new();
    assert!(vault.ensure_root());
    assert!(vault.insert(sample_node("old-node")));
    assert!(vault.replace_tail(0, vec![sample_node("new-node")]));
    assert_eq!(vault.nodes.len(), 2);
    assert_eq!(vault.nodes[0].id, ROOT_NODE_ID);
    assert_eq!(vault.nodes[1].id, "new-node");
    assert!(vault.root().is_some_and(|node| node.immutable));
}

#[test]
fn from_bytes_restores_root_first_for_serialized_vault_without_root() {
    let mut sparse = Vault::new();
    assert!(sparse.insert(sample_node("plain-node")));
    let restored = Vault::from_bytes(&sparse.to_bytes()).expect("restore");
    assert_eq!(restored.nodes.len(), 2);
    assert_eq!(restored.nodes[0].id, ROOT_NODE_ID);
    assert_eq!(restored.nodes[0].layer, ROOT_LAYER);
    assert!(restored.nodes[0].immutable);
    assert_eq!(restored.nodes[1].id, "plain-node");
    assert_eq!(
        restored.root().map(|node| node.id.as_str()),
        Some(ROOT_NODE_ID)
    );
}
