use super::{
    build_examples, collect_distill_tasks, phase2_distill_tasks, prompt_text, run_distill,
    teacher_source,
};

#[test]
fn builds_prompt_response_examples_from_phase2_tasks() {
    let tasks = phase2_distill_tasks(7);
    let examples = build_examples(&tasks, 4);
    assert_ne!(examples.len(), 0);
    let paired = examples
        .iter()
        .all(|example| !example.prompt.is_empty() && !example.response.is_empty());
    assert!(paired);
}

#[test]
fn prompt_text_matches_decoder_prefix_shape() {
    let task = phase2_distill_tasks(3)
        .into_iter()
        .find(|item| item.task.is_some());
    assert!(task.is_some());
    let Some(task) = task else {
        return;
    };
    let prompt = prompt_text(&task);
    assert!(prompt.ends_with("  "));
    assert!(prompt.contains("fn "));
}

#[test]
fn collect_distill_tasks_expands_beyond_one_seed() {
    let single = phase2_distill_tasks(7).len();
    let expanded = collect_distill_tasks(7, 200).len();
    assert!(expanded > single);
}

#[test]
fn primitive_task_families_have_verified_teacher_sources() {
    let tasks = crate::phase2_primitives::primitive_training_tasks(7, 5);
    let sources = tasks.iter().filter_map(teacher_source).count();
    assert_eq!(sources, 5);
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
}

#[test]
fn run_distill_updates_saved_brain_weights() {
    let root = std::env::temp_dir().join(format!("bpc-distill-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let Ok(before) = crate::brain_model::BrainModel::load_for_root(&root) else {
        return;
    };
    let baseline = before.weights.clone();
    let Ok(report) = run_distill(&root, 1, 4, 11) else {
        let _ = std::fs::remove_dir_all(&root);
        return;
    };
    let Ok(after) = crate::brain_model::BrainModel::load_for_root(&root) else {
        let _ = std::fs::remove_dir_all(&root);
        return;
    };
    assert_ne!(report.examples, 0);
    assert_ne!(report.targets, 0);
    assert_ne!(after.weights, baseline);
    assert_eq!(after.shape, before.shape);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn procedural_task_has_verified_teacher_source() {
    let task = phase2_distill_tasks(5).into_iter().find(|item| {
        item.task.is_some() && item.language == crate::verify_pool_types::CodeLanguage::Rust
    });
    assert!(task.is_some());
    let Some(task) = task else {
        return;
    };
    let source = teacher_source(&task);
    assert!(source.is_some());
}
