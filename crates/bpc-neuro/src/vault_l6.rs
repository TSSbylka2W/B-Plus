use crate::neuro_agent::AgentTask;
use std::path::Path;

const MAX_NODES: usize = 6;
const MAX_BODY_CHARS: usize = 300;
const MAX_CONTEXT_CHARS: usize = 1800;

const TAG_ALIASES: [(&str, &[&str]); 9] = [
    ("swar", &["swar", "bit_pack", "byte", "mask", "popcount"]),
    (
        "modinv",
        &["modinv", "modular inverse", "inverse", "modulo", "mod"],
    ),
    (
        "frame",
        &["frame", "header", "checksum", "packet", "nibble"],
    ),
    ("ring", &["ring", "circular", "queue", "buffer"]),
    ("fsm", &["fsm", "state machine", "transition", "state"]),
    (
        "limits",
        &["limits", "bounds", "clamp", "saturat", "overflow"],
    ),
    (
        "conv5d",
        &["conv5d", "convolution", "conv", "kernel", "tile"],
    ),
    ("csr", &["csr", "graph", "adjacency", "neighbor", "edge"]),
    (
        "neuromorphic",
        &["neuromorphic", "lif", "spike", "neuron", "cacheline"],
    ),
];

pub fn semantic_tags(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    for (tag, aliases) in TAG_ALIASES {
        if aliases.iter().any(|alias| lower.contains(alias)) {
            out.push(tag.to_owned());
        }
    }
    out
}

fn node_score(node: &bpc_vault::Node, tags: &[String]) -> i64 {
    if node.layer != 6 {
        return 0;
    }
    let title = node.title.to_ascii_lowercase();
    let body = node.body.to_ascii_lowercase();
    let mut score = 0_i64;
    for tag in tags {
        let empty: &[&str] = &[];
        let aliases = TAG_ALIASES
            .iter()
            .find(|(name, _)| *name == tag.as_str())
            .map_or(empty, |(_, aliases)| *aliases);
        for alias in aliases {
            if title.contains(alias) {
                score = score.saturating_add(8);
            }
            if node
                .tags
                .iter()
                .any(|item| item.eq_ignore_ascii_case(alias))
            {
                score = score.saturating_add(6);
            }
            if body.contains(alias) {
                score = score.saturating_add(2);
            }
        }
    }
    if score > 0
        && node
            .tags
            .iter()
            .any(|item| item == "formula" || item == "axiom")
    {
        score = score.saturating_add(4);
    }
    score
}

fn formula_excerpt(body: &str) -> String {
    let trimmed = body.trim();
    let text = trimmed.find("pattern=").map_or(trimmed, |position| {
        trimmed
            .get(position.saturating_add(8)..)
            .unwrap_or(trimmed)
            .trim()
    });
    text.chars().take(MAX_BODY_CHARS).collect()
}

pub fn inject_context(root: &Path, task: &AgentTask) -> String {
    let spec = task.task.as_deref().unwrap_or("");
    let haystack = format!("{} {} {}", task.signature, spec, task.target_file);
    let tags = semantic_tags(&haystack);
    if tags.is_empty() {
        return String::new();
    }
    let vault = bpc_vault::vault_shared_for(root);
    let mut scored: Vec<(i64, usize)> = vault
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let score = node_score(node, &tags);
            (score > 0).then_some((score, index))
        })
        .collect();
    scored.sort_by(|left, right| right.cmp(left));
    let mut context = String::new();
    let mut count = 0_usize;
    for (_, index) in scored {
        if count >= MAX_NODES {
            break;
        }
        let Some(node) = vault.nodes.get(index) else {
            continue;
        };
        let excerpt = formula_excerpt(&node.body);
        if excerpt.is_empty() {
            continue;
        }
        let line = format!("L6[{}]: {}\n", node.title, excerpt.replace('\n', " "));
        if context.len().saturating_add(line.len()) > MAX_CONTEXT_CHARS {
            break;
        }
        context.push_str(&line);
        count = count.saturating_add(1);
    }
    context
}

pub fn merged_context(
    root: &Path,
    task: &AgentTask,
    base: &str,
    trace: &mut Vec<String>,
) -> String {
    let l6 = inject_context(root, task);
    if l6.trim().is_empty() {
        return base.to_owned();
    }
    trace.push(format!(
        "L6 inject lines={} chars={}",
        l6.lines().count(),
        l6.len()
    ));
    format!("{base}\n{l6}")
}

#[cfg(test)]
mod tests {
    use super::{inject_context, semantic_tags};
    use crate::neuro_agent::AgentTask;
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn semantic_tags_match_hard_task_keywords() {
        let tags = semantic_tags("SWAR mask and modular inverse for frame header with conv tile");
        assert!(tags.iter().any(|tag| tag == "swar"));
        assert!(tags.iter().any(|tag| tag == "modinv"));
        assert!(tags.iter().any(|tag| tag == "frame"));
        assert!(tags.iter().any(|tag| tag == "conv5d"));
        assert_eq!(semantic_tags("plain addition").len(), 0);
    }

    #[test]
    fn injects_layer6_formula_lines_for_swar_spec() {
        let root = std::env::temp_dir().join(format!("bpc-vault-l6-{}", std::process::id()));
        let task = AgentTask::new(
            CodeLanguage::Rust,
            "src/swar.rs",
            "pub fn swar_mask(value: i64) -> i64",
        )
        .with_spec("Use swar byte masks to unpack bytes without branches.");
        let context = inject_context(&root, &task);
        assert!(context.contains("L6["), "{context}");
        assert!(context.to_ascii_lowercase().contains("swar"), "{context}");
    }
}
