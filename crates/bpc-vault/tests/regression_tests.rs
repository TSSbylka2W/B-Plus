use bpc_vault::{
    BRIEFING_LIMIT, CORE_LAYERS, DEFAULT_BUDGET, Node, QueryOptions, Vault, briefing, build_vault,
    load_index, query, sync_workspace,
};
use std::fs;
use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop();
    root.pop();
    root
}

#[test]
fn defaults_are_core_layers_and_1800_budget() {
    let options = QueryOptions::default();
    assert_eq!(options.layers, CORE_LAYERS);
    assert_eq!(options.budget, DEFAULT_BUDGET);
    assert_eq!(DEFAULT_BUDGET, 1800);
}

#[test]
fn corpus_separation_hides_sandbox_until_explicitly_requested() {
    let mut vault = Vault::new();
    let _ = vault.insert(Node::new(
        "src-std-core-bplus",
        1,
        "std/core.bplus",
        &["source", "bplus"],
        "std/core.bplus [lines=4] imports: - sigs: L1..4 fn alpha()",
    ));
    let _ = vault.insert(Node::new(
        "src-examples-sandbox-bplus",
        7,
        "examples/sandbox.bplus",
        &["source", "bplus"],
        "examples/sandbox.bplus [lines=4] imports: - sigs: L1..4 fn alpha()",
    ));
    let default_slice = query(&vault, "alpha", QueryOptions::default());
    assert!(
        default_slice
            .selected
            .iter()
            .any(|id| id == "src-std-core-bplus")
    );
    assert!(
        !default_slice
            .selected
            .iter()
            .any(|id| id == "src-examples-sandbox-bplus")
    );
    assert!(!default_slice.text.contains("examples/"));
    let asked_slice = query(&vault, "example alpha", QueryOptions::default());
    assert!(
        asked_slice
            .selected
            .iter()
            .any(|id| id == "src-std-core-bplus")
    );
    assert!(
        asked_slice
            .selected
            .iter()
            .any(|id| id == "src-examples-sandbox-bplus")
    );
}

#[test]
fn exact_symbol_hits_hash_map_and_survives_roundtrip() {
    let mut vault = Vault::new();
    let tree = "crates/bpc-llvm/src/emit_vector_simd.rs [lines=90] imports: use crate::mir::Mir; sigs: L40..52 pub fn emit_vector_simd(context: &mut Emit, kind: VectorSimdKind) -> bool ;; L60..65 fn helper()";
    let _ = vault.insert(Node::new(
        "tree-project-1",
        4,
        "Project tree #1",
        &["tree", "autosync", "project"],
        tree,
    ));
    let _ = vault.insert(Node::new(
        "src-examples-noise",
        7,
        "examples/noise.bplus",
        &["source", "bplus"],
        "examples/noise.bplus [lines=9] imports: - sigs: L1..9 fn emit_vector_simd_noise()",
    ));
    let loaded = Vault::from_bytes(&vault.to_bytes());
    assert!(loaded.is_ok());
    if let Ok(restored) = loaded {
        let slice = query(&restored, "emit_vector_simd", QueryOptions::default());
        assert!(
            slice
                .selected
                .first()
                .is_some_and(|id| id == "tree-project-1")
        );
        assert!(slice.text.contains("emit_vector_simd"));
        assert!(
            slice
                .text
                .contains("crates/bpc-llvm/src/emit_vector_simd.rs")
        );
        assert!(!slice.text.contains("examples/noise.bplus"));
    }
}

#[test]
fn workspace_source_nodes_store_machine_schema_without_source_preview() {
    let root = std::env::temp_dir().join(format!("bpc-schema-test-{}", std::process::id()));
    let _ = fs::create_dir_all(root.join("std"));
    let _ = fs::write(
        root.join("std").join("sample.bplus"),
        "pure fn widget_count(value: i64) -> i64 {\n    return value + 1\n}\n",
    );
    assert!(sync_workspace(&root).is_ok());
    let loaded = load_index(&root);
    assert!(loaded.is_ok());
    if let Ok(vault) = loaded {
        let node = vault
            .nodes
            .iter()
            .find(|node| node.id == "src-std-sample-bplus");
        assert!(node.is_some());
        if let Some(item) = node {
            assert!(item.body.contains("path") || item.body.contains("std/sample.bplus"));
            assert!(item.body.contains("imports:"));
            assert!(item.body.contains("sigs:"));
            assert!(item.body.contains("L1..3"));
            assert!(!item.body.contains("return value + 1"));
            assert!(!item.body.contains("source preview"));
        }
        assert!(
            !vault
                .nodes
                .iter()
                .any(|node| node.id.starts_with("src-demo-errors"))
        );
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn real_workspace_regression_gate_keeps_compiler_targets_on_top() {
    let root = workspace_root();
    let vault = build_vault(&root);
    assert!(vault.nodes.len() > 100);
    for node in &vault.nodes {
        assert!(!node.id.starts_with("src-demo-errors"), "{}", node.id);
        assert!(!node.body.contains("source preview:"), "{}", node.id);
    }
    let options = QueryOptions::default();
    regression_query_cases(&vault, options);
    regression_ecode_queries(&vault, options);
    regression_briefing_queries(&vault);
}

fn regression_query_cases(vault: &Vault, options: QueryOptions) {
    let cases = [
        (
            "emit_vector_simd",
            "crates/bpc-llvm/src/emit_vector_simd.rs",
            vec!["demo/errors", "examples/"],
        ),
        (
            "thread_spawn E0584",
            "crates/bpc-llvm/src/runtime_thread.rs",
            vec!["demo/errors", "examples/"],
        ),
        (
            "std/mmio addr",
            "std/mmio.bplus",
            vec!["demo/errors", "examples/"],
        ),
        (
            "VectorSimdKind",
            "VectorSimdKind",
            vec!["demo/errors", "examples/"],
        ),
    ];
    for (raw, expected, forbidden) in cases {
        let slice = query(vault, raw, options);
        assert!(!slice.selected.is_empty(), "query `{raw}` returned nothing");
        let lower = slice.text.to_lowercase();
        assert!(
            lower.contains(&expected.to_lowercase()),
            "query `{raw}` missed `{expected}`; selected={:?}; text={}",
            slice.selected,
            slice.text
        );
        for item in &slice.selected {
            assert!(
                !item.starts_with("src-examples-"),
                "query `{raw}` hit {item}"
            );
            assert!(!item.starts_with("src-demo-"), "query `{raw}` hit {item}");
        }
        for bad in forbidden {
            assert!(!lower.contains(bad), "query `{raw}` leaked `{bad}`");
        }
        assert!(
            slice.text.len() <= options.budget * 4 + 256,
            "query `{raw}` exceeded budget: {}",
            slice.text.len()
        );
    }
}

fn regression_ecode_queries(vault: &Vault, options: QueryOptions) {
    let ecode = query(vault, "E0584", options);
    assert_eq!(
        ecode.selected.first().map(String::as_str),
        Some("strict-e05xx")
    );
    assert!(ecode.text.contains("thread_data.rs:91"), "{}", ecode.text);
    assert!(!ecode.text.contains("vault-graph"), "{}", ecode.text);
    assert!(!ecode.text.contains("links:"), "{}", ecode.text);
    let mixed = query(vault, "thread_spawn E0584", options);
    assert!(mixed.selected.iter().any(|id| id == "strict-e05xx"));
    assert!(
        mixed
            .selected
            .iter()
            .filter(|id| id.starts_with("tree-project-"))
            .count()
            <= 2
    );
    assert!(!mixed.selected.iter().any(|id| id.starts_with("doc-tree-")));
    assert!(!mixed.text.contains("links:"));
}

fn regression_briefing_queries(vault: &Vault) {
    let mir = briefing(vault, "add new MIR optimization pass", BRIEFING_LIMIT);
    assert!(mir.contains("- crates/bpc-mir/src/opt.rs [lines="), "{mir}");
    assert!(mir.contains("[L2] Compiler subsystem: MIR"), "{mir}");
    assert!(!mir.contains("TEMPLATE: if !net_addr_port_valid"), "{mir}");
    let e0310 = briefing(vault, "fix strict rule E0310 in bpc-strict", BRIEFING_LIMIT);
    assert!(
        e0310.contains("E0310 [crates/bpc-typecheck/src/checker/aggregate.rs:45]"),
        "{e0310}"
    );
    assert!(
        e0310.contains("- crates/bpc-typecheck/src/checker/aggregate.rs [lines="),
        "{e0310}"
    );
    assert!(!e0310.contains("bpc-cli/src/render.rs"), "{e0310}");
    let llvm = briefing(
        vault,
        "add new stdlib function in std/mmio.bplus",
        BRIEFING_LIMIT,
    );
    assert!(llvm.contains("- std/mmio.bplus [lines="), "{llvm}");
    assert!(llvm.contains("stdlib"), "{llvm}");
}
