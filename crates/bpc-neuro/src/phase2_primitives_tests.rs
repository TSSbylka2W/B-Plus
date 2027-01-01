use super::primitive_training_tasks;
use crate::verify_pool_types::CodeLanguage;

#[test]
fn primitive_tasks_cover_lifetime_atomic_and_streaming() {
    let tasks = primitive_training_tasks(7, 9);
    assert_eq!(tasks.len(), 9);
    assert!(tasks.iter().all(|task| task.language == CodeLanguage::Rust));
    assert!(tasks.iter().any(|task| task.signature.contains("<'a>")));
    assert!(
        tasks
            .iter()
            .any(|task| task.signature.contains("&'a mut [u8]"))
    );
    assert!(
        tasks
            .iter()
            .any(|task| task.signature.starts_with("pub struct "))
    );
    assert!(tasks.iter().any(|task| {
        task.signature.contains("Atomic")
            || task
                .task
                .as_deref()
                .is_some_and(|spec| spec.contains("AtomicUsize"))
    }));
    assert!(
        tasks
            .iter()
            .any(|task| task.signature.contains("chunks: &[&[u8]]"))
    );
    assert!(tasks.iter().all(|task| task.test.is_some()));
    assert!(
        tasks
            .iter()
            .all(|task| task.target_file.to_ascii_lowercase().ends_with(".rs"))
    );
}

#[test]
fn primitive_tasks_are_deterministic_per_seed() {
    let left = primitive_training_tasks(11, 6);
    let right = primitive_training_tasks(11, 6);
    for (first, second) in left.iter().zip(right.iter()) {
        assert_eq!(first.signature, second.signature);
        assert_eq!(first.test, second.test);
        assert_eq!(first.seed, second.seed);
    }
    let other = primitive_training_tasks(12, 6);
    assert_ne!(left[0].test, other[0].test);
}
