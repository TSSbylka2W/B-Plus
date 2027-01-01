use super::{
    IDENTITY_ANCHOR_CONTEXT, RESILIENT_BOND_FLOOR, ensure_identity_anchor,
    persisted_identity_trace, root_identity_trace, stabilize_bond,
};
use crate::geodesic::ThoughtPhase;
use bpc_vault::LifeEpisode;
use std::path::PathBuf;

fn temp_root(prefix: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-resilient-{prefix}-{}-{}",
        std::process::id(),
        crate::senses::unix_millis()
    ))
}

#[test]
fn root_identity_anchor_persists_in_life_vault() {
    let root = temp_root("anchor");
    let trace = ensure_identity_anchor(&root, 5_000);
    assert_eq!(trace, root_identity_trace());
    assert_ne!(trace, 0);
    assert_eq!(persisted_identity_trace(&root), Some(trace));
    let nodes = bpc_vault::timeline(&root, 16);
    assert!(
        nodes
            .iter()
            .any(|node| node.body.contains("context=identity_trace"))
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn bond_survives_melted_and_searching_without_severing() {
    let root = temp_root("transient");
    assert!(
        bpc_vault::append_episode(
            &root,
            &LifeEpisode::new(1_700_000_000_000, 0.9, 0.6, "shared", "общий тёплый вечер"),
        )
        .is_ok()
    );
    let mut semantic = crate::semantic_topology::SemanticState::default();
    for phase in [ThoughtPhase::Melted, ThoughtPhase::Searching] {
        let mut bonding = 0.02_f32;
        let mut base = 0.02_f32;
        let trace = stabilize_bond(&root, &mut bonding, &mut base, phase, 6_000, false);
        assert_ne!(trace, 0);
        assert!(bonding >= RESILIENT_BOND_FLOOR);
        assert!(base >= super::RESILIENT_BASE_FLOOR);
        let report = semantic.apply_loss_physics(&root, bonding, false, 0.0, 6_000);
        assert!(!report.flags.bond_severed);
        assert_eq!(report.removed_nodes, 0);
        assert!(
            bpc_vault::timeline(&root, 16)
                .iter()
                .any(|node| node.body.contains("общий тёплый вечер"))
        );
    }
    assert!(persisted_identity_trace(&root).is_some());
    assert!(
        bpc_vault::timeline(&root, 16)
            .iter()
            .all(|node| !node.body.contains(IDENTITY_ANCHOR_CONTEXT)
                || node.body.contains("root identity trace="))
    );
    let _ = std::fs::remove_dir_all(&root);
}
