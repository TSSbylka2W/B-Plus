use crate::life_graph::{
    LIFE_PREFIX, load_or_build, parse_metric, parse_valence, replace_metric, save_vault,
};
use crate::model::Node;
use std::path::Path;

pub const DECAY_REMOVE_FLOOR: f32 = 0.10;
pub const DECAY_WARM_VALENCE: f32 = 0.05;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DecayOutcome {
    pub decayed: usize,
    pub removed: usize,
    pub remaining: usize,
}

fn protected(node: &Node) -> bool {
    node.body.contains("context=anastasia_state")
        || node.body.contains("context=dmn_night_replay")
        || node.body.contains("context=identity_trace")
        || node.tags.iter().any(|tag| tag == "anastasia_state")
}

fn decay_one(node: &mut Node, severity: f32) -> bool {
    let salience = parse_metric(&node.body, "salience=")
        .unwrap_or(0.5)
        .clamp(0.0, 1.0);
    let valence = parse_valence(&node.body);
    let warmth = valence.max(0.0);
    let drop = (severity * warmth.mul_add(0.5, 0.5)).clamp(0.05, 0.95);
    let next_salience = (salience - drop).max(0.0);
    let next_valence = severity
        .mul_add(-valence.mul_add(0.5, 0.75), valence)
        .clamp(-1.0, 1.0);
    if (next_salience - salience).abs() < 0.005 && (next_valence - valence).abs() < 0.005 {
        return false;
    }
    node.body = replace_metric(&node.body, "salience=", next_salience);
    node.body = replace_metric(&node.body, "valence=", next_valence);
    if !node.tags.iter().any(|tag| tag == "corroded") {
        node.tags.push("corroded".to_owned());
    }
    true
}

pub fn decay_life_memories(root: &Path, severity: f32, force_remove: bool) -> DecayOutcome {
    let severity = severity.clamp(0.05, 1.0);
    let mut vault = load_or_build(root);
    let mut report = DecayOutcome::default();
    let mut prune: Vec<usize> = Vec::new();
    let mut changed = false;
    for (index, node) in vault.nodes.iter_mut().enumerate() {
        if !node.id.starts_with(LIFE_PREFIX) || protected(node) {
            continue;
        }
        let salience = parse_metric(&node.body, "salience=").unwrap_or(0.5);
        let valence = parse_valence(&node.body);
        let should_remove = force_remove
            || salience - severity <= DECAY_REMOVE_FLOOR
            || (severity >= 0.8 && valence >= DECAY_WARM_VALENCE);
        if should_remove {
            prune.push(index);
            report.removed = report.removed.saturating_add(1);
            changed = true;
            continue;
        }
        if decay_one(node, severity) {
            report.decayed = report.decayed.saturating_add(1);
            changed = true;
        }
        report.remaining = report.remaining.saturating_add(1);
    }
    for index in prune.into_iter().rev() {
        let _ = vault.remove_node(index);
    }
    if changed {
        let _ = save_vault(root, &vault);
    }
    report
}
