use bpc_vault::{BRIEFING_LIMIT, briefing, build_vault};
use std::path::Path;

#[test]
fn probe_real_vault() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map_or_default(Path::to_path_buf);
    let vault = build_vault(&root);
    println!("total={}", vault.nodes.len());
    let mut counts = std::collections::BTreeMap::new();
    for node in &vault.nodes {
        let key = node.id.split('-').take(2).collect::<Vec<_>>().join("-");
        *counts.entry(key).or_insert(0_usize) += 1;
    }
    println!("counts={counts:?}");
    for node in vault.nodes.iter().filter(|node| {
        node.id.starts_with("pipeline-")
            || node.id == "types-layout-passport"
            || node.id == "rules-ops-matrix"
    }) {
        println!(
            "NODE {} title={} len={}\n{}",
            node.id,
            node.title,
            node.body.chars().count(),
            node.body
        );
    }
    for needle in [
        "crates/bpc-hir/src/builtins.rs",
        "crates/bpc-backend/src/runtime.rs",
        "std/mmio.bplus",
    ] {
        for node in &vault.nodes {
            if node.body.contains(needle) {
                let line = node
                    .body
                    .lines()
                    .find(|line| line.contains(needle))
                    .unwrap_or("");
                println!("TREE {} => {}", node.id, &line[..line.len().min(260)]);
            }
        }
    }
    let mmio = bpc_vault::query(&vault, "std/mmio addr", bpc_vault::QueryOptions::default());
    println!("MMIO selected={:?}\n{}", mmio.selected, mmio.text);
    let tree_only = bpc_vault::tree_nodes(&root);
    let mut stats = [0_usize; 6];
    let mut entries = 0_usize;
    for node in &tree_only {
        for line in node.body.lines() {
            if let Some(entry) = bpc_vault::parse_tree_entry(line) {
                entries += 1;
                stats[0] += entry.path.len();
                stats[1] += entry.imports.len();
                stats[2] += entry.signatures.iter().map(String::len).sum::<usize>();
                stats[3] += entry.calls.len();
                stats[4] += entry.called_by.len();
                stats[5] += entry.signatures.len();
            }
        }
    }
    println!(
        "TREESTATS nodes={} entries={} stats={:?}",
        tree_only.len(),
        entries,
        stats
    );
    let text = briefing(&vault, "ShuffleLut BuiltinFunction", BRIEFING_LIMIT);
    println!("BRIEFING:\n{text}");
}
