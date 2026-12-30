use crate::bitplane::BitPlane;
use crate::briefing_notes::recent_lines;
use crate::model::{Node, Vault};
use crate::query::{QueryOptions, query_ref};
use crate::search::rank_nodes;
use crate::store::VaultRef;
use crate::terms::weighted_active_terms;

fn vault_view(bytes: &[u8]) -> VaultRef<'_> {
    let parsed = VaultRef::parse(bytes);
    assert!(parsed.is_ok(), "vault bytes must parse");
    parsed.unwrap_or_else(|_| VaultRef {
        nodes: Vec::new(),
        token_index: std::collections::BTreeMap::new(),
        layer_index: std::array::from_fn(|_| BitPlane::empty()),
        symbol_index: std::collections::BTreeMap::new(),
    })
}

fn sample_vault() -> Vault {
    let mut vault = Vault::new();
    let doc_body = "7D память vault архитектура memory vault rules vault memory слои vault memory \
        memory vault architecture subsystem memory vault rules vault memory vault memory";
    let _ = vault.insert(Node::new(
        "doc-agents-md-1",
        4,
        "Doc AGENTS.md lines 1-27",
        &["doc", "rules", "contract", "autosync", "agents-md"],
        doc_body,
    ));
    let subsystem_body = "Vault { nodes, token_index, layer_index } stores 7D memory layers. \
        Memory lives in crates/bpc-vault and crates/bpc-mem-mcp. Architecture maps vault memory \
        subsystem nodes across sessions with recall and briefing.";
    let _ = vault.insert(Node::new(
        "subsystem-vault-memory",
        4,
        "Compiler subsystem: 7D vault and mem7d MCP memory",
        &["subsystem", "vault", "memory", "mem7d", "architecture"],
        subsystem_body,
    ));
    let _ = vault.insert(Node::new(
        "tree-project-0",
        4,
        "tree project chunk 0",
        &["tree", "project"],
        "crates/bpc-vault/src/search.rs:12 fn rank_nodes view mask query now\n\
         crates/bpc-vault/src/search.rs:30 fn weighted_score",
    ));
    vault
}

#[test]
fn conceptual_query_ranks_subsystem_above_rules_doc() {
    let vault = sample_vault();
    let bytes = vault.to_bytes();
    let view = vault_view(&bytes);
    let slice = query_ref(
        &view,
        "7D память слои vault архитектура",
        QueryOptions {
            layers: 0x7f,
            budget: 900,
        },
    );
    assert_eq!(
        slice.selected.first().map(String::as_str),
        Some("subsystem-vault-memory")
    );
}

#[test]
fn code_query_ranks_tree_entry_above_docs() {
    let vault = sample_vault();
    let bytes = vault.to_bytes();
    let view = vault_view(&bytes);
    let mut mask = BitPlane::empty();
    for plane in &view.layer_index {
        mask.union_assign(plane);
    }
    let ranked = rank_nodes(&view, &mask, "rank_nodes search.rs", 0);
    assert_eq!(ranked.first(), Some(&2));
}

#[test]
fn direct_terms_outweigh_synonyms() {
    let vault = sample_vault();
    let bytes = vault.to_bytes();
    let view = vault_view(&bytes);
    let weights = weighted_active_terms(&view, "память");
    let direct = weights
        .iter()
        .find(|(term, _)| term == "памят")
        .map_or(0.0, |(_, weight)| *weight);
    let synonym = weights
        .iter()
        .find(|(term, _)| term == "memory")
        .map_or(0.0, |(_, weight)| *weight);
    assert!(direct > synonym, "direct={direct} synonym={synonym}");
}

#[test]
fn recent_lines_hide_duplicate_fact_prefix_and_clip() {
    let mut vault = Vault::new();
    let fact = "bpc-memory-7d: ranking prioritizes direct query terms over synonym expansions \
        and reduces documentation noise in broad recalls";
    let mut node = Node::new("mem-test", 3, fact, &["memory"], fact);
    node.stamp = 10;
    assert!(vault.insert(node));
    let lines = recent_lines(&vault, 2);
    assert_eq!(lines.len(), 1);
    let line = &lines[0];
    assert!(line.chars().count() <= 190, "line too long: {}", line.len());
    assert_eq!(line.matches("bpc-memory-7d:").count(), 1, "{line}");
}
