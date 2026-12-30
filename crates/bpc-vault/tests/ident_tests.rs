use bpc_vault::{Node, QueryOptions, Vault, query, query_identifiers};

#[test]
fn identifiers_extract_snake_case_paths_and_stems() {
    let ids = query_identifiers("emit_vector_simd_ops std/mmio.bplus VectorSimdKind");
    assert!(ids.contains(&"emit_vector_simd_ops".to_owned()));
    assert!(ids.contains(&"std/mmio.bplus".to_owned()));
    assert!(ids.contains(&"std/mmio".to_owned()));
    assert!(ids.contains(&"mmio".to_owned()));
    assert!(ids.contains(&"vectorsimdkind".to_owned()));
    assert!(query_identifiers("emit_vector_compare").contains(&"emit_vector_compare".to_owned()));
}

#[test]
fn tree_nodes_matching_identifiers_rank_first() {
    let mut vault = Vault::new();
    let tree = "crates/bpc-backend/src/emit_vector_simd_ops.rs [lines=90] imports: use crate::emit::Emitter; sigs: L8..18 fn emit_simd_cmpeq_sse(element: VectorElement) calls: - called_by: emit@crates/bpc-backend/src/emit_vector_simd.rs:30";
    let other = "crates/bpc-backend/src/emit_vector_compare.rs [lines=90] imports: - sigs: L6..20 fn emit_vector_unary(instr: &MirInstr) calls: -";
    let _ = vault.insert(Node::new(
        "tree-project-1",
        4,
        "Project tree #1",
        &["tree", "project"],
        tree,
    ));
    let _ = vault.insert(Node::new(
        "tree-project-2",
        4,
        "Project tree #2",
        &["tree", "project"],
        other,
    ));
    let slice = query(&vault, "emit_vector_simd_ops", QueryOptions::default());
    assert_ne!(slice.selected.len(), 0);
    assert!(
        slice
            .selected
            .first()
            .is_some_and(|id| id == "tree-project-1"),
        "{:?}",
        slice.selected
    );
    assert!(
        slice.text.contains("emit_vector_simd_ops.rs"),
        "{}",
        slice.text
    );
}
