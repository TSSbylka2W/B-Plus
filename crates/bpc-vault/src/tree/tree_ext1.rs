use super::{
    FileCalls, Node, Path, RawEntry, TreeEntry, called_by, emit_chunks, format_calls,
    format_tree_entry, fs, raw_entry_with_path, source_files,
};
pub fn tree_nodes(root: &Path) -> Vec<Node> {
    let raw: Vec<RawEntry> = source_files(root)
        .iter()
        .filter_map(|path| {
            let rel = path.strip_prefix(root).unwrap_or(path);
            let text = rel.to_string_lossy().replace('\\', "/");
            let source = fs::read_to_string(path).ok()?;
            Some(raw_entry_with_path(&text, &source))
        })
        .collect();
    let files: Vec<FileCalls> = raw
        .iter()
        .map(|entry| FileCalls {
            path: entry.path.clone(),
            spans: entry.spans.clone(),
        })
        .collect();
    let graph = called_by(&files);
    let entries: Vec<String> = raw
        .into_iter()
        .map(|entry| {
            let by = graph.get(&entry.path).cloned().unwrap_or_default();
            let calls = format_calls(&entry.spans);
            let imports = if entry.imports == "-" {
                String::new()
            } else {
                entry.imports
            };
            format_tree_entry(&TreeEntry {
                path: entry.path,
                lines: entry.lines,
                imports,
                signatures: entry.signatures,
                bodies: entry.bodies,
                calls,
                called_by: by,
            })
        })
        .collect();
    emit_chunks(&entries)
}
