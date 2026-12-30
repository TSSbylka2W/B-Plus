use super::{Vault, CompilerGraph, error_code_label, error_penalty, REWARD_BASE, PATCH_PREFIX};
pub fn compiler_graph_from_vault(vault: &Vault) -> CompilerGraph {
    let mut graph = CompilerGraph::new();
    for node in &vault.nodes {
        let Some(code) = error_code_label(&node.id) else {
            continue;
        };
        let penalty = i64::from(error_penalty(&code));
        let weight = REWARD_BASE.saturating_sub(penalty);
        let tags: Vec<&str> = node.tags.iter().map(String::as_str).collect();
        for tag in &tags {
            graph.add_hyperlink(&code, &[], tag, 0);
        }
        let patch = format!("{PATCH_PREFIX}{code}");
        graph.add_hyperlink(&code, &tags, &patch, weight);
    }
    graph
}
