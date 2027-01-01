use crate::model::{Node, Vault};

const STDLIB_MAP: &str = include_str!("../assets/rust_stdlib_map.txt");

fn parse_header(line: &'static str) -> Option<(&'static str, Vec<&'static str>)> {
    let rest = line.strip_prefix("@section ")?;
    let (name, tags) = rest.split_once('|')?;
    let mut all: Vec<&'static str> = Vec::new();
    for tag in tags.split(',') {
        let trimmed = tag.trim();
        if !trimmed.is_empty() {
            all.push(trimmed);
        }
    }
    all.push("l1_stdlib");
    all.push("rust");
    all.push("immutable");
    Some((name.trim(), all))
}

fn flush(
    vault: &mut Vault,
    name: &'static str,
    tags: &[&'static str],
    lines: &mut Vec<&'static str>,
) {
    if lines.is_empty() {
        return;
    }
    let body = lines.join("\n");
    let id = format!("l1-stdlib-{name}");
    let title = format!("L1_STDLIB {name} — Rust core/std signatures");
    let mut node = Node::new(&id, 1, &title, tags, &body);
    node.stamp = 2;
    if vault.insert(node)
        && let Some(item) = vault.nodes.iter_mut().find(|item| item.id == id)
    {
        item.immutable = true;
    }
    lines.clear();
}

pub fn add_stdlib(vault: &mut Vault) {
    let mut current: Option<(&'static str, Vec<&'static str>)> = None;
    let mut lines: Vec<&'static str> = Vec::new();
    for line in STDLIB_MAP.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("@section ") {
            if let Some((name, tags)) = current.take() {
                flush(vault, name, &tags, &mut lines);
            }
            current = parse_header(trimmed);
            continue;
        }
        if !trimmed.is_empty() {
            lines.push(trimmed);
        }
    }
    if let Some((name, tags)) = current {
        flush(vault, name, &tags, &mut lines);
    }
}

#[cfg(test)]
mod tests {
    use super::add_stdlib;
    use crate::model::Vault;

    #[test]
    fn loads_stdlib_signatures_as_protected_layer_one_nodes() {
        let mut vault = Vault::new();
        add_stdlib(&mut vault);
        let node = vault
            .nodes
            .iter()
            .find(|item| item.id == "l1-stdlib-slices");
        assert!(node.is_some(), "slices node missing");
        let Some(node) = node else {
            return;
        };
        assert_eq!(node.layer, 1);
        assert!(node.immutable);
        assert!(node.body.contains("windows"));
        assert!(node.body.contains("zero_alloc=true"));
        let atomic = vault
            .nodes
            .iter()
            .any(|item| item.id == "l1-stdlib-atomics" && item.body.contains("fetch_add"));
        assert!(atomic, "atomics node missing fetch_add");
    }
}
