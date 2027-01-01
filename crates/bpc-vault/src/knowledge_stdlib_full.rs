use crate::model::{Node, Vault};

const RUST_FULL_MAP: &str = include_str!("../assets/rust_stdlib_full_map.txt");

fn sanitize_id(path: &str) -> String {
    let mut id = String::from("l1-stdlib-full-");
    for ch in path.chars() {
        if ch.is_ascii_alphanumeric() {
            id.push(ch.to_ascii_lowercase());
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    id.trim_end_matches('-').to_owned()
}

fn parse_header(line: &str) -> Option<(String, Vec<String>, String)> {
    let rest = line.strip_prefix("@file ")?;
    let mut parts = rest.split('|');
    let path = parts.next()?.trim().to_owned();
    let marker = parts.next()?.trim().to_owned();
    let tags_part = parts.next().unwrap_or("");
    let mut tags: Vec<String> = Vec::new();
    for tag in tags_part.split(',') {
        let trimmed = tag.trim();
        if !trimmed.is_empty() {
            tags.push(trimmed.to_owned());
        }
    }
    tags.push("l1_stdlib_full".to_owned());
    tags.push("rust".to_owned());
    tags.push("immutable".to_owned());
    Some((path, tags, marker))
}

fn flush(
    vault: &mut Vault,
    path: &str,
    tags: &[String],
    marker: &str,
    lines: &mut Vec<&'static str>,
) {
    if lines.is_empty() {
        return;
    }
    let mut body = String::new();
    body.push_str(marker);
    body.push('\n');
    body.push_str(&lines.join("\n"));
    let id = sanitize_id(path);
    let title = format!("L1_STDLIB_FULL {path}");
    let tag_refs: Vec<&str> = tags.iter().map(String::as_str).collect();
    let mut node = Node::new(&id, 1, &title, &tag_refs, &body);
    node.stamp = 2;
    if vault.insert(node)
        && let Some(item) = vault.nodes.iter_mut().find(|item| item.id == id)
    {
        item.immutable = true;
    }
    lines.clear();
}

pub fn add_stdlib_full(vault: &mut Vault) {
    let mut current: Option<(String, Vec<String>, String)> = None;
    let mut lines: Vec<&'static str> = Vec::new();
    for line in RUST_FULL_MAP.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("@file ") {
            if let Some((path, tags, marker)) = current.take() {
                flush(vault, &path, &tags, &marker, &mut lines);
            }
            current = parse_header(trimmed);
            continue;
        }
        if !trimmed.is_empty() {
            lines.push(trimmed);
        }
    }
    if let Some((path, tags, marker)) = current {
        flush(vault, &path, &tags, &marker, &mut lines);
    }
}

#[cfg(test)]
mod tests {
    use super::add_stdlib_full;
    use crate::model::Vault;

    #[test]
    fn loads_every_local_rust_source_file_as_protected_layer_one_node() {
        let mut vault = Vault::new();
        add_stdlib_full(&mut vault);
        assert!(vault.nodes.len() >= 3000, "{}", vault.nodes.len());
        let slice = vault
            .nodes
            .iter()
            .find(|item| item.id == "l1-stdlib-full-library-core-src-slice-mod-rs");
        assert!(slice.is_some(), "slice full node missing");
        if let Some(node) = slice {
            assert_eq!(node.layer, 1);
            assert!(node.immutable);
            assert!(node.body.contains("zero_alloc=true"));
            assert!(node.title.contains("library/core/src/slice/mod.rs"));
        }
        let alloc = vault
            .nodes
            .iter()
            .find(|item| item.id == "l1-stdlib-full-library-alloc-src-string-rs");
        assert!(alloc.is_some_and(|item| item.body.contains("zero_alloc=false")));
    }
}
