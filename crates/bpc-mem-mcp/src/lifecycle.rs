use bpc_vault::{MAX_NODES, Node, Vault, unix_now};
use std::collections::BTreeMap;

const ANCHOR_THRESHOLD: usize = 8;
const ANCHOR_MIN_GROUP: usize = 3;
const ANCHOR_PREFIX: &str = "mem-anchor-";

fn is_anchor(node: &Node) -> bool {
    node.id.starts_with(ANCHOR_PREFIX)
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "misc".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn group_of(node: &Node) -> Option<(u8, String)> {
    if !node.id.starts_with("mem-") || is_anchor(node) {
        return None;
    }
    let topic = node
        .tags
        .iter()
        .find(|tag| !matches!(tag.as_str(), "memory" | "mem7d"))
        .cloned()
        .unwrap_or_else(|| format!("layer{}", node.layer));
    Some((node.layer, topic.to_ascii_lowercase()))
}

fn anchor_id(layer: u8, topic: &str) -> String {
    format!("{ANCHOR_PREFIX}l{layer}-{}", slug(topic))
}

pub fn consolidate_group(vault: &mut Vault, layer: u8, topic: &str) -> bool {
    let mut indices: Vec<usize> = vault
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            group_of(node)
                .is_some_and(|(node_layer, node_topic)| node_layer == layer && node_topic == topic)
        })
        .map(|(index, _)| index)
        .collect();
    if indices.len() < ANCHOR_MIN_GROUP {
        return false;
    }
    indices.sort_by_key(|index| {
        vault
            .nodes
            .get(*index)
            .map_or((u32::MAX, u64::MAX), |node| (node.hits, node.stamp))
    });
    let mut facts = Vec::new();
    let mut total_hits = 0_u32;
    let mut latest = 0_u64;
    for index in &indices {
        if let Some(node) = vault.nodes.get(*index) {
            total_hits = total_hits.saturating_add(node.hits);
            latest = latest.max(node.stamp);
            let body = node.body.replace('\n', " ");
            facts.push(format!("- [archived] {}: {}", node.title, body.trim()));
        }
    }
    indices.sort_unstable_by(|left, right| right.cmp(left));
    for index in indices {
        let _ = vault.remove_node(index);
    }
    let id = anchor_id(layer, topic);
    let joined = facts.join("\n");
    if let Some(index) = vault.nodes.iter().position(|node| node.id == id)
        && let Some(mut anchor) = vault.nodes.get(index).cloned()
    {
        anchor.body.push('\n');
        anchor.body.push_str(&joined);
        anchor.hits = anchor.hits.saturating_add(total_hits);
        anchor.stamp = anchor.stamp.max(latest).max(unix_now());
        return vault.update_node(index, anchor);
    }
    let body = format!(
        "Anchor summary L{layer} {topic} ({} facts)\n{joined}",
        facts.len()
    );
    let title = format!("Anchor L{layer} {topic} summary");
    let tags = ["memory", "mem7d", "anchor", "archived", topic];
    let mut anchor = Node::new(&id, layer, &title, &tags, &body);
    anchor.hits = total_hits;
    anchor.stamp = latest.max(unix_now());
    vault.insert(anchor)
}

pub fn maybe_consolidate(vault: &mut Vault, layer: u8, topic: &str) -> bool {
    let count = vault
        .nodes
        .iter()
        .filter(|node| {
            group_of(node)
                .is_some_and(|(node_layer, node_topic)| node_layer == layer && node_topic == topic)
        })
        .count();
    if count >= ANCHOR_THRESHOLD {
        consolidate_group(vault, layer, topic)
    } else {
        false
    }
}

fn eviction_tier(node: &Node) -> Option<u8> {
    if is_anchor(node) || node.id.starts_with("tree-project-") || node.id.starts_with("pipeline-") {
        return None;
    }
    if node.id.starts_with("src-") {
        return if node.layer == 7 { Some(0) } else { None };
    }
    if node.id.starts_with("mem-") {
        let postmortem = node.tags.iter().any(|tag| tag == "postmortem");
        return Some(if postmortem { 2 } else { 1 });
    }
    None
}

fn pick_eviction(vault: &Vault) -> Option<usize> {
    vault
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            eviction_tier(node).map(|tier| (tier, node.hits, node.stamp, index))
        })
        .min_by_key(|&(tier, hits, stamp, index)| (tier, hits, stamp, index))
        .map(|(_, _, _, index)| index)
}

pub fn make_room(vault: &mut Vault) -> bool {
    if vault.nodes.len() < MAX_NODES {
        return true;
    }
    let mut counts: BTreeMap<(u8, String), usize> = BTreeMap::new();
    for node in &vault.nodes {
        if let Some(key) = group_of(node) {
            *counts.entry(key).or_default() += 1;
        }
    }
    if let Some(((layer, topic), _)) = counts
        .into_iter()
        .filter(|(_, count)| *count >= ANCHOR_MIN_GROUP)
        .max_by_key(|(_, count)| *count)
        && consolidate_group(vault, layer, &topic)
    {
        return true;
    }
    if let Some(index) = pick_eviction(vault) {
        let _ = vault.remove_node(index);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{ANCHOR_THRESHOLD, maybe_consolidate, pick_eviction};
    use bpc_vault::{Node, Vault};

    #[test]
    fn many_small_facts_collapse_into_anchor() {
        let mut vault = Vault::new();
        let mut last_layer = 0_u8;
        let mut last_topic = String::new();
        for index in 0..ANCHOR_THRESHOLD {
            let id = format!("mem-fact-{index}");
            let node = Node::new(
                &id,
                7,
                &format!("Fact {index}"),
                &["memory", "mem7d", "patterns"],
                &format!("fact body {index}"),
            );
            last_layer = node.layer;
            last_topic = "patterns".to_owned();
            let _ = vault.insert(node);
        }
        let merged = maybe_consolidate(&mut vault, last_layer, &last_topic);
        assert!(merged);
        assert_eq!(vault.nodes.len(), 1);
        assert!(
            vault
                .nodes
                .first()
                .is_some_and(|node| node.id.starts_with("mem-anchor-"))
        );
        assert!(
            vault
                .nodes
                .first()
                .is_some_and(|node| node.body.contains("[archived]"))
        );
    }

    #[test]
    fn eviction_order_prefers_source_then_facts_then_postmortems() {
        let mut vault = Vault::new();
        let mut postmortem = Node::new(
            "mem-post",
            3,
            "Post",
            &["memory", "mem7d", "postmortem"],
            "Симптом -> Причина -> Как проверять",
        );
        postmortem.hits = 2;
        let _ = vault.insert(postmortem);
        let _ = vault.insert(Node::new(
            "mem-fact",
            7,
            "Fact",
            &["memory", "mem7d", "patterns"],
            "fact body",
        ));
        let _ = vault.insert(Node::new(
            "src-example",
            7,
            "example.bplus",
            &["source", "bplus", "project"],
            "body",
        ));
        let first = pick_eviction(&vault).and_then(|index| vault.nodes.get(index));
        assert_eq!(first.map(|node| node.id.as_str()), Some("src-example"));
        let _ = vault.remove_node(2);
        let second = pick_eviction(&vault).and_then(|index| vault.nodes.get(index));
        assert_eq!(second.map(|node| node.id.as_str()), Some("mem-fact"));
        let _ = vault.remove_node(1);
        let third = pick_eviction(&vault).and_then(|index| vault.nodes.get(index));
        assert_eq!(third.map(|node| node.id.as_str()), Some("mem-post"));
    }

    #[test]
    fn consolidation_removes_exact_nodes_when_activity_order_differs() {
        let mut vault = Vault::new();
        for index in 0..8_u32 {
            let id = format!("mem-fact-{index}");
            let mut node = Node::new(
                &id,
                7,
                &format!("Fact {index}"),
                &["memory", "mem7d", "patterns"],
                &format!("fact body {index}"),
            );
            node.hits = 8 - index;
            node.stamp = u64::from(8 - index);
            let _ = vault.insert(node);
        }
        let _ = vault.insert(Node::new(
            "mem-keep",
            2,
            "Keep",
            &["memory", "mem7d", "memory"],
            "keep body",
        ));
        let merged = maybe_consolidate(&mut vault, 7, "patterns");
        assert!(merged);
        assert_eq!(vault.nodes.len(), 2);
        assert!(vault.nodes.iter().any(|node| node.id == "mem-keep"));
        let anchor = vault
            .nodes
            .iter()
            .find(|node| node.id == "mem-anchor-l7-patterns");
        for index in 0..8_u32 {
            let marker = format!("fact body {index}");
            assert!(anchor.is_some_and(|node| node.body.contains(&marker)));
        }
    }
}
