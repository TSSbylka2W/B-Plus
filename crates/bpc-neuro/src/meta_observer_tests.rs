use super::{MetaObserver, autobiography_grounding, recall_autobiography};
use crate::mind_systems::parliament::Faction;
use crate::senses::unix_millis;
use crate::workspace::GlobalWorkspace;
use std::fs;

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "bpc-meta-{name}-{}-{}",
        std::process::id(),
        unix_millis()
    ));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

#[test]
fn meta_observer_detects_inner_shifts_and_compresses_autobiography() {
    let root = temp_root("shifts");
    let mut workspace = GlobalWorkspace::new();
    let first = workspace.step(&root, "привет");
    let mut observer = MetaObserver::new();
    assert_eq!(observer.observe(&first, 1_000).len(), 0);
    let mut second = first.clone();
    second.neuromod.norepinephrine = (first.neuromod.norepinephrine + 0.7).min(1.0);
    second.neuromod.guardedness = 0.92;
    second.latent.hidden_pain = 0.85;
    second.outcome.pain = true;
    second.semantic.distortion_milli = 720;
    second.parliament.winner = Faction::Guardian;
    second.parliament.tension = 0.66;
    let observations = observer.observe(&second, 2_000);
    assert!(
        observations
            .iter()
            .any(|item| item.shift.label() == "anxiety_rise")
    );
    assert!(observations.iter().any(|item| item.shift.label() == "pain"));
    assert!(
        observations
            .iter()
            .any(|item| item.shift.label() == "dilemma")
    );
    assert!(observer.self_model.observations >= 3);
    let chapter = observer.compress(3_000);
    assert!(chapter.is_some(), "autobiography chapter expected");
    if let Some(chapter) = chapter {
        assert!(observer.persist_chapter(&root, &chapter).is_ok());
        assert!(chapter.summary.contains("тревога") || chapter.summary.contains("больно"));
    }
    assert!(observer.self_model.summary().contains("глава"));
    let recalled = recall_autobiography(&root, 4);
    assert_eq!(recalled.len(), 1);
    assert!(recalled[0].contains("Автобиография"));
    let grounding = autobiography_grounding(&root);
    assert!(grounding.starts_with("autobiography: "));
    assert!(grounding.contains("Автобиография"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn observe_and_compress_persists_when_pending_reaches_threshold() {
    let root = temp_root("persist");
    let mut workspace = GlobalWorkspace::new();
    let first = workspace.step(&root, "привет");
    let mut observer = MetaObserver::new();
    observer.observe(&first, 500);
    let mut second = first.clone();
    second.neuromod.norepinephrine = 1.0;
    second.neuromod.guardedness = 1.0;
    second.latent.hidden_pain = 1.0;
    second.outcome.pain = true;
    second.semantic.distortion_milli = 900;
    second.parliament.winner = Faction::Guardian;
    second.parliament.tension = 0.8;
    let chapter = observer.observe_and_compress(&second, 1_500, Some(&root));
    assert!(chapter.is_some());
    assert_ne!(recall_autobiography(&root, 2).len(), 0);
    let _ = fs::remove_dir_all(&root);
}
