use bpc_vault::{Node, Vault, plane_bytes_for_nodes};

#[test]
fn vault_inserts_far_past_512_nodes() {
    let mut vault = Vault::new();
    for index in 0..4096_usize {
        let node = Node::new(
            &format!("scale-{index}"),
            1,
            "scale node",
            &["scale"],
            "value",
        );
        assert!(vault.insert(node));
    }
    assert_eq!(vault.nodes.len(), 4096);
    assert_eq!(vault.layer_mask(1).count(), 4096);
    assert!(plane_bytes_for_nodes(100_000) > 12_000);
}
