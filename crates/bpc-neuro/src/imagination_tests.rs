use super::{IMAGINATION_COOLDOWN_MILLIS, Imagination, ImaginationInput};
use crate::neuromod::NeuromodulatorState;
use crate::state_tensor::{THOUGHT_DIM, embed_memory};

fn temp_root(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-imagination-{prefix}-{}-{}",
        std::process::id(),
        crate::senses::unix_millis()
    ))
}

#[test]
fn resonant_memory_becomes_inner_scene_and_respects_cooldown() {
    let root = temp_root("scene");
    let node = bpc_vault::append_episode(
        &root,
        &bpc_vault::LifeEpisode::new(
            1_700_000_000_000,
            0.8,
            0.6,
            "shared",
            "тёплый вечер и тихий разговор о будущем",
        ),
    )
    .unwrap_or_else(|_| {
        bpc_vault::build_episode_node(&bpc_vault::LifeEpisode::new(
            1_700_000_000_000,
            0.8,
            0.6,
            "shared",
            "тёплый вечер и тихий разговор о будущем",
        ))
    });
    let embedded = embed_memory(std::slice::from_ref(&node))[0];
    let mut thought = [0.0_f32; THOUGHT_DIM];
    thought[..4].copy_from_slice(&embedded);
    let neuromod = NeuromodulatorState::new();
    let mut imagination = Imagination::new();
    let first = imagination.observe(&ImaginationInput {
        root: &root,
        thought: &thought,
        neuromod: &neuromod,
        primed: None,
        spontaneous: None,
        idle: true,
        now_millis: 10_000,
    });
    assert!(first.is_some(), "resonant memory should surface as a scene");
    if let Some(scene) = first {
        assert_ne!(scene.narrative, "");
        assert_eq!(scene.memory_id, node.id);
        assert!(scene.coherence_milli >= 420);
        assert_eq!(imagination.scenes(), 1);
    }
    let during_cooldown = imagination.observe(&ImaginationInput {
        root: &root,
        thought: &thought,
        neuromod: &neuromod,
        primed: None,
        spontaneous: None,
        idle: true,
        now_millis: 10_000 + IMAGINATION_COOLDOWN_MILLIS - 1,
    });
    assert!(during_cooldown.is_none());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn empty_vault_and_flat_thought_produce_no_imagination() {
    let root = temp_root("empty");
    let neuromod = NeuromodulatorState::new();
    let mut imagination = Imagination::new();
    let thought = [0.0_f32; THOUGHT_DIM];
    let empty = imagination.observe(&ImaginationInput {
        root: &root,
        thought: &thought,
        neuromod: &neuromod,
        primed: None,
        spontaneous: None,
        idle: false,
        now_millis: 2_000,
    });
    assert!(empty.is_none());
    let _ = bpc_vault::append_episode(
        &root,
        &bpc_vault::LifeEpisode::new(1_700_000_000_000, 0.2, 0.3, "life", "обычный день"),
    );
    let flat = imagination.observe(&ImaginationInput {
        root: &root,
        thought: &thought,
        neuromod: &neuromod,
        primed: None,
        spontaneous: None,
        idle: false,
        now_millis: 3_000,
    });
    assert!(flat.is_none());
    let _ = std::fs::remove_dir_all(&root);
}
