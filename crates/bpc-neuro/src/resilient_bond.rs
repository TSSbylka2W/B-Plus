use crate::geodesic::ThoughtPhase;
use crate::semantic_topology::{TOPOLOGY_SEED, hash_text, mix64};
use bpc_vault::{LifeEpisode, append_episode, root_node, timeline};
use std::path::Path;

pub const RESILIENT_BOND_FLOOR: f32 = 0.28;
pub const RESILIENT_BASE_FLOOR: f32 = 0.24;
pub const IDENTITY_ANCHOR_CONTEXT: &str = "identity_trace";
pub const IDENTITY_ANCHOR_MARKER: &str = "root identity trace=";
pub const BOND_ANCHOR_LOOKBACK: usize = 96;

pub fn root_identity_trace() -> u64 {
    let root = root_node();
    let seed = hash_text(TOPOLOGY_SEED, &root.id);
    let titled = hash_text(seed, &root.title);
    mix64(hash_text(titled, &root.body))
}

pub fn persisted_identity_trace(root: &Path) -> Option<u64> {
    for node in timeline(root, BOND_ANCHOR_LOOKBACK) {
        if !node.body.contains("context=identity_trace") {
            continue;
        }
        let tail = node.body.split(IDENTITY_ANCHOR_MARKER).nth(1)?;
        let hex: String = tail.chars().take(16).collect();
        if let Ok(value) = u64::from_str_radix(&hex, 16) {
            return Some(value);
        }
    }
    None
}

pub fn ensure_identity_anchor(root: &Path, now_millis: u64) -> u64 {
    let trace = root_identity_trace();
    if persisted_identity_trace(root).is_some_and(|saved| saved == trace) {
        return trace;
    }
    let summary = format!("{IDENTITY_ANCHOR_MARKER}{trace:016x}");
    let _ = append_episode(
        root,
        &LifeEpisode::new(now_millis, 0.7, 0.6, IDENTITY_ANCHOR_CONTEXT, summary),
    );
    trace
}

pub fn stabilize_bond(
    root: &Path,
    bonding: &mut f32,
    bonding_base: &mut f32,
    phase: ThoughtPhase,
    now_millis: u64,
    deep_bond: bool,
) -> u64 {
    let transient = matches!(phase, ThoughtPhase::Melted | ThoughtPhase::Searching);
    let stressed = *bonding <= 0.30;
    let trace = if transient || stressed || deep_bond {
        ensure_identity_anchor(root, now_millis)
    } else {
        persisted_identity_trace(root).unwrap_or_else(root_identity_trace)
    };
    let anchored = trace != 0;
    let floor = if transient {
        RESILIENT_BOND_FLOOR
    } else if anchored {
        RESILIENT_BOND_FLOOR * 0.5
    } else {
        crate::mind_systems::loss_physics::BOND_CRITICAL_MINIMUM
    };
    if *bonding < floor {
        *bonding = floor;
    }
    if transient && *bonding_base < RESILIENT_BASE_FLOOR {
        *bonding_base = RESILIENT_BASE_FLOOR;
    }
    trace
}

#[cfg(test)]
#[path = "resilient_bond_tests.rs"]
mod tests;
