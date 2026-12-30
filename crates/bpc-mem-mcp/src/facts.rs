use crate::lifecycle::{make_room, maybe_consolidate};
use crate::vault_io::{open_vault, save_vault, vault_root};
use bpc_vault::{
    MAX_NODES, Node, SIMILARITY_THRESHOLD, Vault, fact_similarity, sync_if_stale, unix_now,
    validate_note,
};
use std::path::Path;

const TITLE_CHARS: usize = 80;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fact_id(domain: &str, fact: &str) -> String {
    let mut hash = FNV_OFFSET;
    let normalized = domain.trim().to_ascii_lowercase();
    let bytes = normalized.bytes().chain([0]).chain(fact.trim().bytes());
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("mem-{hash:016x}")
}

fn fact_title(fact: &str, limit: usize) -> String {
    fact.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(limit)
        .collect()
}

fn domain_info(domain: &str, fact: &str) -> (u8, Vec<String>) {
    let lower = domain.trim().to_ascii_lowercase();
    let (layer, tags): (u8, Vec<&str>) = match lower.as_str() {
        "1" | "syntax" => (1, vec!["memory", "mem7d", "syntax"]),
        "2" | "types" | "memory" | "types-memory" | "types_and_memory" => {
            (2, vec!["memory", "mem7d", "memory"])
        }
        "postmortem" | "post-mortem" | "errors:postmortem" | "postmortem:errors" => {
            (3, vec!["memory", "mem7d", "errors", "postmortem"])
        }
        "3" | "contracts" | "errors" | "contracts-errors" | "contracts_and_errors" => {
            (3, vec!["memory", "mem7d", "errors"])
        }
        "4" | "deps" | "dependencies" | "graph" | "dependency-graph" => {
            (4, vec!["memory", "mem7d", "deps"])
        }
        "5" | "hardware" | "hw" => (5, vec!["memory", "mem7d", "hardware"]),
        "6" | "testing" | "tests" => (6, vec!["memory", "mem7d", "testing"]),
        _ => (7, vec!["memory", "mem7d", "patterns"]),
    };
    let mut owned: Vec<String> = tags.into_iter().map(str::to_owned).collect();
    let fact_lower = fact.to_ascii_lowercase();
    let has_symptom = fact_lower.contains("симптом") || fact_lower.contains("symptom");
    let has_cause = fact_lower.contains("причина") || fact_lower.contains("cause");
    let has_check = fact_lower.contains("провер")
        || fact_lower.contains("verify")
        || fact_lower.contains("check");
    if has_symptom && has_cause && has_check && !owned.iter().any(|tag| tag == "postmortem") {
        owned.push("postmortem".to_owned());
    }
    (layer, owned)
}

fn group_topic(tags: &[String]) -> String {
    tags.iter()
        .find(|tag| !matches!(tag.as_str(), "memory" | "mem7d"))
        .cloned()
        .unwrap_or_else(|| "patterns".to_owned())
}

fn merge_tags(existing: &[String], incoming: &[String]) -> Vec<String> {
    let mut merged = existing.to_vec();
    for tag in incoming {
        if !merged.iter().any(|item| item == tag) {
            merged.push(tag.clone());
        }
    }
    merged
}

fn update_existing(
    vault: &mut Vault,
    index: usize,
    existing: &Node,
    candidate: &Node,
    similarity: f64,
    domain: &str,
) -> Result<String, String> {
    let tags = merge_tags(&existing.tags, &candidate.tags);
    let mut replacement = candidate.clone();
    replacement.id.clone_from(&existing.id);
    replacement.tags = tags;
    replacement.hits = existing.hits;
    replacement.stamp = unix_now();
    let id = replacement.id.clone();
    let layer = replacement.layer;
    if !vault.update_node(index, replacement) {
        return Err(format!("7D vault rejected update for `{id}`"));
    }
    Ok(format!(
        "updated: {id} (layer {layer}, domain {domain}, similarity {similarity:.2}, nodes {}/{MAX_NODES})",
        vault.nodes.len()
    ))
}

fn find_similar(vault: &Vault, candidate: &Node) -> Option<(usize, f64, Node)> {
    vault
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.id.starts_with("mem-") && !node.id.starts_with("mem-anchor-"))
        .map(|(index, node)| (index, fact_similarity(candidate, node)))
        .filter(|(_, similarity)| *similarity > SIMILARITY_THRESHOLD)
        .max_by(|left, right| left.1.total_cmp(&right.1))
        .and_then(|(index, similarity)| {
            vault
                .nodes
                .get(index)
                .cloned()
                .map(|node| (index, similarity, node))
        })
}

fn persist(root: &Path, vault: &mut Vault, message: String) -> Result<String, String> {
    vault.move_tree_to_tail();
    save_vault(root, vault)?;
    Ok(message)
}

pub fn store_tool(fact: &str, domain: &str) -> Result<String, String> {
    let fact = fact.trim();
    let domain = domain.trim();
    if fact.is_empty() {
        return Err("`fact` must not be empty".to_owned());
    }
    if domain.is_empty() {
        return Err("`domain` must not be empty".to_owned());
    }
    let root = vault_root();
    let _ = sync_if_stale(&root);
    let mut vault = open_vault(&root);
    let id = fact_id(domain, fact);
    if let Some(existing) = vault.nodes.iter().find(|node| node.id == id) {
        return Ok(format!(
            "unchanged: {} (layer {}, domain {})\n{}",
            existing.id, existing.layer, domain, existing.body
        ));
    }
    validate_note(&root, &vault, fact)?;
    let (layer, tags) = domain_info(domain, fact);
    let topic = group_topic(&tags);
    let tag_refs: Vec<&str> = tags.iter().map(String::as_str).collect();
    let title = fact_title(fact, TITLE_CHARS);
    let mut candidate = Node::new(&id, layer, &title, &tag_refs, fact);
    candidate.stamp = unix_now();
    if let Some((index, similarity, existing)) = find_similar(&vault, &candidate) {
        let message =
            update_existing(&mut vault, index, &existing, &candidate, similarity, domain)?;
        return persist(&root, &mut vault, message);
    }
    if vault.nodes.len() >= MAX_NODES && !make_room(&mut vault) {
        return Err(format!(
            "7D vault is full ({MAX_NODES} nodes) and nothing can be archived or evicted"
        ));
    }
    if !vault.insert(candidate) {
        return Err(format!("7D vault rejected node `{id}`"));
    }
    let archived = maybe_consolidate(&mut vault, layer, &topic);
    let suffix = if archived {
        ", archived into anchor"
    } else {
        ""
    };
    let message = format!(
        "stored: {id} (layer {layer}, domain {domain}, nodes {}/{MAX_NODES}{suffix})",
        vault.nodes.len()
    );
    persist(&root, &mut vault, message)
}
