use super::{AutoTrainConfig, run_auto_train_with, should_update_golden};
use crate::weak_class_cycle::WeakClass;

#[test]
fn updates_golden_only_when_nn_solved_grows() {
    assert!(should_update_golden(0, 1));
    assert!(should_update_golden(2, 3));
    assert!(!should_update_golden(0, 0));
    assert!(!should_update_golden(3, 2));
}

#[test]
fn auto_train_returns_without_training_when_classes_are_solved() {
    let root = std::env::temp_dir().join(format!("bpc-auto-train-{}", std::process::id()));
    let config = AutoTrainConfig {
        rounds: 3,
        ..AutoTrainConfig::default()
    };
    let report = run_auto_train_with(&root, &config, |_| {
        vec![WeakClass {
            name: "hard_v3:streaming_decoder".to_owned(),
            nn_solved: 2,
            total: 2,
            partial: 0,
            compiled: 2,
        }]
    });
    assert!(report.is_ok());
    if let Ok(value) = report {
        assert_eq!(value.rounds, 0);
        assert_eq!(value.training_tasks, 0);
        assert_eq!(value.before_nn, 2);
        assert_eq!(value.after_nn, 2);
        assert_eq!(value.golden_updates, 0);
        assert_eq!(value.rollbacks, 0);
        assert_eq!(value.weak_classes.len(), 0);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn auto_train_handles_zero_rounds() {
    let root = std::env::temp_dir().join(format!("bpc-auto-train-zero-{}", std::process::id()));
    let config = AutoTrainConfig {
        rounds: 0,
        ..AutoTrainConfig::default()
    };
    let report = run_auto_train_with(&root, &config, |_| {
        vec![WeakClass {
            name: "hard_v3:zero_copy_parser".to_owned(),
            nn_solved: 0,
            total: 1,
            partial: 0,
            compiled: 1,
        }]
    });
    assert!(report.is_ok());
    if let Ok(value) = report {
        assert_eq!(value.rounds, 0);
        assert_eq!(value.before_nn, 0);
        assert_eq!(value.after_nn, 0);
    }
    let _ = std::fs::remove_dir_all(&root);
}
