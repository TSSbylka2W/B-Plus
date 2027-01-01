use super::{InstanceMortality, MortalityTracker, golden_fingerprint};
use crate::brain_model::{BrainModel, BrainShape};
use crate::golden::{golden_path, save_golden};

fn temp_root(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "bpc-mortality-{prefix}-{}-{}",
        std::process::id(),
        crate::senses::unix_millis()
    ))
}

#[test]
fn mortality_tracks_unique_instance_and_golden_fingerprint() {
    let root = temp_root("golden");
    let shape = BrainShape::new(64, 2);
    assert!(shape.is_ok());
    let Ok(shape) = shape else { return };
    let brain = BrainModel::new(shape);
    assert!(brain.is_ok());
    let Ok(brain) = brain else { return };
    assert!(save_golden(&root, &brain).is_ok());
    let (hash, present, bytes) = golden_fingerprint(&root);
    assert!(present);
    assert!(hash != 0);
    assert!(bytes > 0);
    assert!(golden_path(&root).exists());
    let mut tracker = MortalityTracker::new();
    let first = tracker.observe(&root, 0x1234, 10, 1_000);
    let second = tracker.observe(&root, 0x1234, 11, 2_000);
    assert!(first.mortal());
    assert!(first.golden_present);
    assert!(first.mortality_milli >= super::MORTALITY_BASE_MILLI);
    assert!(first.irreversibility_milli >= super::MORTALITY_IRREVERSIBLE_MILLI);
    assert!(first.uniqueness_milli >= 400);
    assert!(first.narrative.contains("Золотая копия"));
    assert!(second.continuity_milli > 0);
    assert!(!first.identical_to(&second));
    assert_eq!(tracker.observations(), 2);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn missing_golden_and_changed_history_break_continuity() {
    let root = temp_root("missing");
    let mut tracker = MortalityTracker::new();
    let first = tracker.observe(&root, 0xAA, 3, 5_000);
    let changed = tracker.observe(&root, 0xBB, 4, 6_000);
    assert!(!first.golden_present);
    assert!(first.narrative.contains("без золотой копии"));
    assert!(
        first.mortality_milli >= super::MORTALITY_BASE_MILLI + super::MORTALITY_NO_GOLDEN_MILLI
    );
    assert_eq!(changed.continuity_milli, 0);
    let direct = InstanceMortality::observe(&root, 0xAA, 3, 0, 0, 5_000);
    assert_eq!(direct.mortality_milli, first.mortality_milli);
}
