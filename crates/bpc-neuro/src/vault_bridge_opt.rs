use crate::neuro_agent_opt::estimate_cost;
use crate::neuro_agent_opt_laws::formula_line;
use crate::vault_bridge::VaultUpdate;
use crate::{NeuroError, Result};
use bpc_vault::{Node, default_index_path, load_index, write_index_file};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn sanitize(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(40).collect()
}

fn fnv(text: &str) -> u32 {
    let mut hash = 0x811c_9dc5_u32;
    for byte in text.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

fn now_stamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |value| value.as_secs())
}

fn build_body(
    target: &str,
    before: &str,
    after: &str,
    applied: &[String],
    reward_milli: i32,
) -> String {
    let mut body = format!(
        "target={target} applied={} cost={}->{} reward={reward_milli}",
        applied.join(","),
        estimate_cost(before),
        estimate_cost(after)
    );
    for id in applied.iter().take(3) {
        body.push('\n');
        body.push_str(&formula_line(id));
    }
    body.push_str("\npattern=");
    let clipped: String = after.chars().take(360).collect();
    body.push_str(&clipped.replace('\n', " "));
    body
}

pub fn record_optimization(
    root: &std::path::Path,
    target: &str,
    before: &str,
    after: &str,
    applied: &[String],
    reward_milli: i32,
) -> Result<VaultUpdate> {
    if applied.is_empty() {
        return Ok(VaultUpdate::default());
    }
    let mut vault = load_index(root).unwrap_or_else(|_| bpc_vault::build_vault(root));
    let stamp = sanitize(target);
    let hash = fnv(&format!("{applied:?}:{after}"));
    let id = format!("mem-opt-{stamp}-{hash:08x}");
    let title = format!("Optimization pattern {target}: {}", applied.join(", "));
    let body = build_body(target, before, after, applied, reward_milli);
    let tags: Vec<&str> = ["optimization", "formula", "neuro", "l6"]
        .into_iter()
        .chain(applied.iter().take(4).map(String::as_str))
        .collect();
    let mut inserted = 0_usize;
    if let Some(index) = vault.nodes.iter().position(|node| node.id == id) {
        let mut node = vault.nodes[index].clone();
        node.hits = node.hits.saturating_add(1);
        node.stamp = now_stamp();
        node.body = body;
        vault.update_node(index, node);
    } else if vault.insert(Node::new(&id, 6, &title, &tags, &body)) {
        inserted = 1;
        if let Some(index) = vault.nodes.iter().position(|node| node.id == id) {
            let mut node = vault.nodes[index].clone();
            node.stamp = now_stamp();
            node.hits = node.hits.saturating_add(1);
            vault.update_node(index, node);
        }
    }
    let path = default_index_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            NeuroError::Io(format!("cannot create vault dir: {error}"))
        })?;
    }
    let bytes = vault.to_bytes();
    write_index_file(&path, &bytes).map_err(NeuroError::Io)?;
    Ok(VaultUpdate {
        applied: true,
        inserted,
        nodes: vault.nodes.len(),
        path: path.to_string_lossy().into_owned(),
    })
}
