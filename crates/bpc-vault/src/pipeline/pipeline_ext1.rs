use super::{Path, Node, definition_variants, scan_mentions, trace_line, emit_nodes, DEFS};
pub fn pipeline_nodes_for(root: &Path, defs: &[(&str, &str)]) -> Vec<Node> {
    let variants: Vec<Vec<(String, usize)>> = defs
        .iter()
        .map(|(enum_name, path)| definition_variants(root, path, enum_name))
        .collect();
    let hits = scan_mentions(root, defs, &variants);
    let mut nodes = Vec::new();
    for (def_index, (enum_name, _)) in defs.iter().enumerate() {
        let lines: Vec<String> = variants
            .get(def_index)
            .into_iter()
            .flatten()
            .filter_map(|(variant, _)| {
                let slots = hits.get(def_index)?.get(variant)?;
                Some(trace_line(enum_name, variant, slots))
            })
            .collect();
        let lower = enum_name.to_ascii_lowercase();
        let prefix = format!("pipeline-{lower}");
        let title = format!("Pipeline trace {enum_name}");
        let tags = ["pipeline", "trace", "compiler", "autosync", lower.as_str()];
        nodes.extend(emit_nodes(&prefix, &title, &tags, &lines));
    }
    nodes
}

pub fn pipeline_nodes(root: &Path) -> Vec<Node> {
    pipeline_nodes_for(root, &DEFS)
}
