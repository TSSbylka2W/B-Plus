use crate::brain_distill_eval::{EvalStats, evaluate, prepare_examples};
use crate::brain_distill_ops::collect_epoch_ops;
use crate::brain_model::BrainModel;
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::code_tokenizer::CodeTokenizer;
use crate::gpu_brain::train_brain;

pub const DEFAULT_DISTILL_EPOCHS: usize = 1;
pub const DEFAULT_DISTILL_MARGIN: i64 = 4;
pub const DEFAULT_DISTILL_LR: i32 = 1;
pub const DEFAULT_DISTILL_MAX_DELTA: i32 = 1;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DistillExample {
    pub prompt: Vec<u32>,
    pub response: Vec<u32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DistillConfig {
    pub epochs: usize,
    pub margin: i64,
    pub learning_rate: i32,
    pub max_delta: i32,
}

impl Default for DistillConfig {
    fn default() -> Self {
        Self {
            epochs: DEFAULT_DISTILL_EPOCHS,
            margin: DEFAULT_DISTILL_MARGIN,
            learning_rate: DEFAULT_DISTILL_LR,
            max_delta: DEFAULT_DISTILL_MAX_DELTA,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DistillReport {
    pub examples: usize,
    pub epochs: usize,
    pub targets: usize,
    pub correct_before: usize,
    pub correct_after: usize,
    pub accuracy_before_milli: i64,
    pub accuracy_after_milli: i64,
    pub loss_before_milli: i64,
    pub loss_after_milli: i64,
    pub updates: usize,
    pub ops: usize,
    pub backend: String,
    pub golden_updated: bool,
}

fn milli_part(part: usize, total: usize) -> i64 {
    let part = i64::try_from(part).unwrap_or(0);
    let total = i64::try_from(total).unwrap_or(1).max(1);
    part.saturating_mul(1000) / total
}

fn fill_metrics(report: &mut DistillReport, before: EvalStats, after: EvalStats) {
    report.targets = after.targets;
    report.correct_before = before.correct;
    report.correct_after = after.correct;
    report.accuracy_before_milli = milli_part(before.correct, before.targets);
    report.accuracy_after_milli = milli_part(after.correct, after.targets);
    report.loss_before_milli = before.loss_milli;
    report.loss_after_milli = after.loss_milli;
}

pub fn train_teacher_forced(
    model: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    examples: &[DistillExample],
    config: &DistillConfig,
) -> DistillReport {
    let vocab = tokenizer.len();
    let prepared = prepare_examples(examples, vocab);
    let mut report = DistillReport {
        examples: prepared.len(),
        epochs: config.epochs,
        backend: "cpu-reference".to_owned(),
        ..DistillReport::default()
    };
    if prepared.is_empty() || config.epochs == 0 || vocab == 0 || model.shape.neurons == 0 {
        return report;
    }
    let before = evaluate(model, vocab, &prepared, config.margin);
    for _ in 0..config.epochs {
        let ops = collect_epoch_ops(model, vocab, &prepared, config);
        if ops.is_empty() {
            break;
        }
        let trained = train_brain(model, &ops);
        report.updates = report.updates.saturating_add(trained.updates);
        report.ops = report.ops.saturating_add(trained.ops);
        report.backend = trained.backend;
    }
    let after = evaluate(model, vocab, &prepared, config.margin);
    fill_metrics(&mut report, before, after);
    report
}

pub fn encode_example(
    tokenizer: &CodeTokenizer,
    prompt_text: &str,
    response_text: &str,
) -> Option<DistillExample> {
    let prompt: Vec<u32> = tokenizer
        .encode(prompt_text)
        .into_iter()
        .take(CONTEXT_TOKEN_LIMIT)
        .collect();
    let response: Vec<u32> = tokenizer.encode(response_text);
    if prompt.is_empty() || response.is_empty() {
        return None;
    }
    Some(DistillExample { prompt, response })
}

#[cfg(test)]
#[path = "brain_distill_tests.rs"]
mod tests;
