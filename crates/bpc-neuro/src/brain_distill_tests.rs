use super::{DistillConfig, encode_example, train_teacher_forced};
use crate::brain_model::{BrainModel, BrainShape};
use crate::code_tokenizer::CodeTokenizer;

fn sample_example() -> Option<super::DistillExample> {
    let tokenizer = CodeTokenizer::seeded();
    encode_example(
        &tokenizer,
        "pub fn add_pair(first: i64, second: i64) -> i64",
        "return ",
    )
}

#[test]
fn teacher_forcing_changes_weights_and_lowers_loss() {
    let tokenizer = CodeTokenizer::seeded();
    let Some(example) = sample_example() else {
        return;
    };
    let Ok(shape) = BrainShape::new(4096, 1) else {
        return;
    };
    let Ok(mut model) = BrainModel::new(shape) else {
        return;
    };
    let before = model.weights.clone();
    let config = DistillConfig {
        epochs: 8,
        margin: 4,
        learning_rate: 1,
        max_delta: 1,
    };
    let report = train_teacher_forced(&mut model, &tokenizer, &[example], &config);
    assert_eq!(report.examples, 1);
    assert!(report.targets > 0);
    assert_ne!(before, model.weights);
    assert!(report.ops > 0, "{report:?}");
    assert!(
        report.loss_after_milli < report.loss_before_milli,
        "{report:?}"
    );
    assert!(
        report.accuracy_after_milli >= report.accuracy_before_milli,
        "{report:?}"
    );
}

#[test]
fn empty_dataset_keeps_weights_unchanged() {
    let tokenizer = CodeTokenizer::seeded();
    let Ok(shape) = BrainShape::new(32, 1) else {
        return;
    };
    let Ok(mut model) = BrainModel::new(shape) else {
        return;
    };
    let before = model.weights.clone();
    let report = train_teacher_forced(&mut model, &tokenizer, &[], &DistillConfig::default());
    assert_eq!(report.examples, 0);
    assert_eq!(report.targets, 0);
    assert_eq!(report.ops, 0);
    assert_eq!(before, model.weights);
}

#[test]
fn encode_example_rejects_empty_text() {
    let tokenizer = CodeTokenizer::seeded();
    assert!(encode_example(&tokenizer, "", "return 1").is_none());
    assert!(encode_example(&tokenizer, "fn f()", "").is_none());
}
