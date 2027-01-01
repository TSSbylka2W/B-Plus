use crate::model::{Node, Vault};
use std::fs;
use std::path::Path;

const PRIMITIVES: [(&str, &str, &str); 5] = [
    (
        "prim-slice-mut",
        "&mut [u8] checked indexing primitive",
        "fn write_byte(buf: &mut [u8], index: usize, value: u8) {\n    if index < buf.len() {\n        buf[index] = value;\n    }\n}",
    ),
    (
        "prim-slice-get",
        "&[T] safe get primitive",
        "let value = buf.get(index).copied().unwrap_or(0);\nlet inside = index < buf.len();",
    ),
    (
        "prim-atomic-u64",
        "AtomicU64 Acquire Release primitive",
        "let value = counter.load(Ordering::Acquire);\ncounter.store(next, Ordering::Release);\nlet old = counter.fetch_add(delta, Ordering::AcqRel);",
    ),
    (
        "prim-swar-mask",
        "SWAR byte mask primitive",
        "let shifted = (word >> shift) & 0xff;\nlet cleared = word & !(0xff << shift);\nlet inserted = cleared | (value << shift);",
    ),
    (
        "prim-global-when",
        "B+ Global capability and when primitive",
        "fn choose(cap: Global, value: i64, limit: i64) -> i64 {\n    if cap != cap {\n        return 0\n    }\n    return when {\n        value < 0 => 0,\n        value > limit => limit,\n        _ => value\n    }\n}",
    ),
];

pub fn add_primitives(vault: &mut Vault) {
    let tags = ["primitive", "atomic", "corpus"];
    for (id, title, body) in PRIMITIVES {
        let _ = vault.insert(Node::new(id, 6, title, &tags, body));
    }
}

fn corpus_layer(relative: &str) -> u8 {
    if relative.contains("corpus/math_mastery/") {
        return 6;
    }
    if Path::new(relative)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
    {
        6
    } else {
        7
    }
}

pub fn corpus_primitive_nodes(root: &Path) -> Vec<Node> {
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    for name in ["math_laws", "math_mastery"] {
        let directory = root.join("corpus").join(name);
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for path in entries
            .filter_map(std::result::Result::ok)
            .map(|entry| entry.path())
        {
            if path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| matches!(ext, "bplus" | "rs"))
            {
                paths.push(path);
            }
        }
    }
    paths.sort();
    let mut nodes = Vec::new();
    for path in paths {
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        if source.trim().is_empty() || source.len() > 32_768 {
            continue;
        }
        let id = format!(
            "math-{}",
            relative
                .chars()
                .map(|ch| if ch.is_ascii_alphanumeric() {
                    ch.to_ascii_lowercase()
                } else {
                    '-'
                })
                .collect::<String>()
                .trim_matches('-')
        );
        let tags = ["primitive", "math", "corpus"];
        let title = format!("Math law {relative}");
        nodes.push(Node::new(
            &id,
            corpus_layer(&relative),
            &title,
            &tags,
            &source,
        ));
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::{add_primitives, corpus_primitive_nodes};
    use crate::model::Vault;
    use std::path::Path;

    #[test]
    fn primitive_nodes_cover_slices_atomics_swar_and_global() {
        let mut vault = Vault::new();
        add_primitives(&mut vault);
        assert_eq!(vault.nodes.len(), 5);
        assert!(
            vault
                .nodes
                .iter()
                .any(|node| node.body.contains("buf.get("))
        );
        assert!(
            vault
                .nodes
                .iter()
                .any(|node| node.body.contains("Ordering::Acquire"))
        );
        assert!(vault.nodes.iter().any(|node| node.body.contains("when {")));
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."));
        let nodes = corpus_primitive_nodes(root);
        assert!(nodes.iter().all(|node| !node.id.contains("benchmark")));
    }
}
