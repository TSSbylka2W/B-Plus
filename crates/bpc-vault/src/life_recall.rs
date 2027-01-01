use crate::life_graph::{
    LIFE_PREFIX, load_shared, parse_metric, parse_valence, replace_metric, save_vault,
};
use crate::model::{Node, Vault};
use std::path::Path;

fn query_terms(query: &str) -> Vec<String> {
    let lower = query.to_lowercase();
    let mut terms = Vec::new();
    for raw in lower.split(|ch: char| !ch.is_alphanumeric()) {
        if raw.chars().count() >= 3 && !terms.iter().any(|known| known == raw) {
            terms.push(raw.to_owned());
        }
    }
    terms
}

fn term_score(node: &Node, terms: &[String]) -> i32 {
    if terms.is_empty() {
        return 0;
    }
    let haystack = format!("{} {} {}", node.title, node.tags.join(" "), node.body).to_lowercase();
    let matches = terms
        .iter()
        .filter(|term| haystack.contains(term.as_str()))
        .count();
    i32::try_from(matches).map_or(i32::MAX, |value| value.saturating_mul(100))
}

fn mood_bonus(affinity: f32) -> i32 {
    if affinity >= 0.9 {
        50
    } else if affinity >= 0.75 {
        40
    } else if affinity >= 0.6 {
        30
    } else if affinity >= 0.5 {
        20
    } else {
        10
    }
}

fn rank_nodes(vault: &Vault, query: &str, valence: f32, limit: usize) -> Vec<(usize, Node)> {
    if limit == 0 {
        return Vec::new();
    }
    let terms = query_terms(query);
    let target = valence.clamp(-1.0, 1.0);
    let mut scored: Vec<(i32, usize, Node)> = vault
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.id.starts_with(LIFE_PREFIX))
        .map(|(index, node)| {
            let affinity = (parse_valence(&node.body) - target)
                .abs()
                .mul_add(-0.5, 1.0);
            let score = term_score(node, &terms).saturating_add(mood_bonus(affinity));
            (score, index, node.clone())
        })
        .collect();
    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| right.2.stamp.cmp(&left.2.stamp))
            .then_with(|| right.2.id.cmp(&left.2.id))
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(_, index, node)| (index, node))
        .collect()
}

pub fn recall_life(root: &Path, query: &str, limit: usize) -> Vec<Node> {
    if limit == 0 {
        return Vec::new();
    }
    let vault = load_shared(root);
    rank_nodes(&vault, query, 0.0, limit)
        .into_iter()
        .map(|(_, node)| node)
        .collect()
}

fn reconsolidate(node: &mut Node, current_valence: f32, now_millis: u64) {
    let old_valence = parse_valence(&node.body);
    let target = current_valence.clamp(-1.0, 1.0);
    let blended = target.mul_add(0.4, old_valence * 0.6).clamp(-1.0, 1.0);
    let old_salience = parse_metric(&node.body, "salience=")
        .unwrap_or(0.5)
        .clamp(0.0, 1.0);
    let shift = (blended - old_valence).abs();
    let salience = shift.mul_add(0.3, old_salience + 0.2).min(1.0);
    node.body = replace_metric(&node.body, "valence=", blended);
    node.body = replace_metric(&node.body, "salience=", salience);
    node.hits = node.hits.saturating_add(1);
    node.stamp = now_millis / 1000;
}

pub fn recall_life_for_state(root: &Path, query: &str, valence: f32, limit: usize) -> Vec<Node> {
    if limit == 0 {
        return Vec::new();
    }
    let mut vault = load_shared(root);
    let ranked = rank_nodes(&vault, query, valence, limit);
    let mut recalled = Vec::with_capacity(ranked.len());
    let mut changed = false;
    for (index, mut node) in ranked {
        let old_body = node.body.clone();
        let old_stamp = node.stamp;
        let old_hits = node.hits;
        reconsolidate(
            &mut node,
            valence,
            crate::query::unix_now().saturating_mul(1000),
        );
        if node.body != old_body || node.stamp != old_stamp || node.hits != old_hits {
            let owned = std::sync::Arc::make_mut(&mut vault);
            let _ = owned.update_node(index, node.clone());
            changed = true;
        }
        recalled.push(node);
    }
    if changed {
        let _ = save_vault(root, &vault);
    }
    recalled
}

pub fn timeline(root: &Path, limit: usize) -> Vec<Node> {
    let vault = load_shared(root);
    let mut nodes: Vec<Node> = vault
        .nodes
        .iter()
        .filter(|node| node.id.starts_with(LIFE_PREFIX))
        .cloned()
        .collect();
    nodes.sort_by(|left, right| {
        right
            .stamp
            .cmp(&left.stamp)
            .then_with(|| right.id.cmp(&left.id))
    });
    nodes.truncate(limit);
    nodes
}
