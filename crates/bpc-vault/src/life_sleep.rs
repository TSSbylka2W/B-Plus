use crate::life_graph::{
    LIFE_PREFIX, load_or_build, parse_metric, replace_metric, save_vault,
};
use crate::model::Node;
use std::path::Path;

pub const SLEEP_MIN_AGE_MILLIS: u64 = 6 * 60 * 60 * 1000;
pub const SLEEP_MAX_AGE_MILLIS: u64 = 30 * 24 * 60 * 60 * 1000;
pub const SLEEP_PRUNE_SALIENCE: f32 = 0.25;
pub const SLEEP_DECAY: f32 = 0.80;
pub const SLEEP_FLOOR_SALIENCE: f32 = 0.05;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SleepReport {
    pub decayed: usize,
    pub pruned: usize,
    pub preserved: usize,
}

fn parse_millis(body: &str, key: &str) -> Option<u64> {
    let start = body.find(key)?;
    let rest = &body[start.saturating_add(key.len())..];
    rest.split_whitespace().next()?.parse::<u64>().ok()
}

fn node_time(node: &Node) -> u64 {
    parse_millis(&node.body, "time=").unwrap_or_else(|| node.stamp.saturating_mul(1000))
}

fn should_prune(node: &Node, salience: f32, age: u64) -> bool {
    salience < SLEEP_PRUNE_SALIENCE
        || (node.hits == 0 && age >= SLEEP_MAX_AGE_MILLIS && salience <= 0.5)
}

fn decay_node(node: &mut Node, salience: f32) -> bool {
    let next = (salience * SLEEP_DECAY).max(SLEEP_FLOOR_SALIENCE);
    if (next - salience).abs() < 0.005 {
        return false;
    }
    node.body = replace_metric(&node.body, "salience=", next);
    true
}

pub fn sleep_consolidate(root: &Path, now_millis: u64) -> SleepReport {
    let mut vault = load_or_build(root);
    let mut report = SleepReport::default();
    let mut prune_indices: Vec<usize> = Vec::new();
    let mut changed = false;
    for (index, node) in vault.nodes.iter_mut().enumerate() {
        if !node.id.starts_with(LIFE_PREFIX) {
            continue;
        }
        let age = now_millis.saturating_sub(node_time(node));
        if age < SLEEP_MIN_AGE_MILLIS {
            report.preserved = report.preserved.saturating_add(1);
            continue;
        }
        let salience = parse_metric(&node.body, "salience=")
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        if should_prune(node, salience, age) {
            prune_indices.push(index);
            report.pruned = report.pruned.saturating_add(1);
            changed = true;
            continue;
        }
        if decay_node(node, salience) {
            report.decayed = report.decayed.saturating_add(1);
            changed = true;
        } else {
            report.preserved = report.preserved.saturating_add(1);
        }
    }
    for index in prune_indices.into_iter().rev() {
        let _ = vault.remove_node(index);
    }
    if changed {
        let _ = save_vault(root, &vault);
    }
    report
}
