use super::{
    WEAK_CLASS_TRAINING_TASKS, WeakClass, failed_classes, frontier_classes, per_class_budget,
    run_automatic_cycle, training_tasks_for,
};

#[test]
fn selects_only_zero_nn_solved_classes() {
    let outcomes = vec![
        WeakClass {
            name: "zero_copy_parser".to_owned(),
            nn_solved: 0,
            total: 4,
            partial: 1,
            compiled: 4,
        },
        WeakClass {
            name: "streaming_decoder".to_owned(),
            nn_solved: 2,
            total: 4,
            partial: 0,
            compiled: 4,
        },
        WeakClass {
            name: "atomic_spsc_ring".to_owned(),
            nn_solved: 0,
            total: 0,
            partial: 0,
            compiled: 0,
        },
    ];
    assert_eq!(
        failed_classes(&outcomes),
        vec!["zero_copy_parser".to_owned()]
    );
    assert_eq!(
        frontier_classes(&outcomes),
        vec!["zero_copy_parser".to_owned()]
    );
    let blank = vec![WeakClass {
        name: "hard_v3:lcs".to_owned(),
        nn_solved: 0,
        total: 8,
        partial: 0,
        compiled: 0,
    }];
    assert_eq!(frontier_classes(&blank).len(), 0);
}

#[test]
fn focuses_training_tasks_on_requested_weak_pattern() {
    let parser = training_tasks_for("zero_copy_parser", 7, WEAK_CLASS_TRAINING_TASKS);
    assert_eq!(parser.len(), WEAK_CLASS_TRAINING_TASKS);
    assert!(parser.iter().all(|task| task.signature.contains("<'a>")));
    assert!(parser.iter().all(|task| task.test.is_some()));

    let atomic = training_tasks_for("atomic_spsc_ring", 7, WEAK_CLASS_TRAINING_TASKS);
    assert_eq!(atomic.len(), WEAK_CLASS_TRAINING_TASKS);
    assert!(atomic.iter().all(|task| {
        task.task
            .as_deref()
            .is_some_and(|spec| spec.contains("AtomicUsize"))
    }));

    let stream = training_tasks_for("streaming_decoder", 7, WEAK_CLASS_TRAINING_TASKS);
    assert_eq!(stream.len(), WEAK_CLASS_TRAINING_TASKS);
    assert!(
        stream
            .iter()
            .all(|task| task.signature.contains("chunks: &[&[u8]]"))
    );
}

#[test]
fn training_tasks_are_seeded_and_bounded() {
    let first = training_tasks_for("streaming_decoder", 11, 4);
    let second = training_tasks_for("streaming_decoder", 11, 4);
    let other = training_tasks_for("streaming_decoder", 12, 4);
    assert_eq!(first.len(), 4);
    for (left, right) in first.iter().zip(second.iter()) {
        assert_eq!(left.signature, right.signature);
        assert_eq!(left.test, right.test);
    }
    assert_ne!(first[0].test, other[0].test);
    assert_eq!(training_tasks_for("unknown", 3, 0).len(), 0);
}

#[test]
fn automatic_cycle_stops_when_no_weak_class_remains() {
    let root = std::env::temp_dir().join(format!("bpc-weak-cycle-{}", std::process::id()));
    let sandbox = root.join("sandbox");
    let config = crate::phase2_types::Phase2Config::default();
    let report = run_automatic_cycle(&root, &sandbox, &config, 5, 2, |_| {
        vec![WeakClass {
            name: "streaming_decoder".to_owned(),
            nn_solved: 1,
            total: 2,
            partial: 0,
            compiled: 2,
        }]
    });
    assert!(report.is_ok());
    if let Ok(value) = report {
        assert_eq!(value.rounds, 0);
        assert_eq!(value.weak_classes.len(), 0);
        assert_eq!(value.training_tasks, 0);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn splits_round_budget_across_weak_classes() {
    assert_eq!(per_class_budget(128, 8), 16);
    assert_eq!(per_class_budget(128, 3), 42);
    assert_eq!(per_class_budget(128, 0), 128);
    assert_eq!(per_class_budget(1, 8), 1);
}
