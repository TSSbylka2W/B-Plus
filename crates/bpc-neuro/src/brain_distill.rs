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
pub const FIRST_TOKEN_BOOST_TOKENS: usize = 5;
pub const FIRST_TOKEN_BOOST_FACTOR: i32 = 4;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DistillExample {
    pub prompt: Vec<u32>,
    pub response: Vec<u32>,
    pub weight: i32,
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

fn run_teacher_forced(
    model: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    examples: &[DistillExample],
    config: &DistillConfig,
    measure: bool,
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
    let trace = std::env::var("BPC_DISTILL_TRACE").ok().as_deref() == Some("1");
    let start = std::time::Instant::now();
    let before = measure.then(|| evaluate(model, vocab, &prepared, config.margin));
    if trace && measure {
        eprintln!("DISTILL eval_before_ms={}", start.elapsed().as_millis());
    }
    for _ in 0..config.epochs {
        let collect_start = std::time::Instant::now();
        let ops = collect_epoch_ops(model, vocab, &prepared, config);
        let collect_ms = collect_start.elapsed().as_millis();
        if ops.is_empty() {
            break;
        }
        let train_start = std::time::Instant::now();
        let trained = train_brain(model, &ops);
        if trace {
            eprintln!(
                "DISTILL collect_ms={collect_ms} train_ms={} ops={} backend={}",
                train_start.elapsed().as_millis(),
                ops.len(),
                trained.backend
            );
        }
        report.updates = report.updates.saturating_add(trained.updates);
        report.ops = report.ops.saturating_add(trained.ops);
        report.backend = trained.backend;
    }
    if let Some(before) = before {
        let eval_start = std::time::Instant::now();
        let after = evaluate(model, vocab, &prepared, config.margin);
        if trace {
            eprintln!("DISTILL eval_after_ms={}", eval_start.elapsed().as_millis());
        }
        fill_metrics(&mut report, before, after);
    }
    report
}

pub fn train_teacher_forced(
    model: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    examples: &[DistillExample],
    config: &DistillConfig,
) -> DistillReport {
    run_teacher_forced(model, tokenizer, examples, config, true)
}

pub fn train_teacher_forced_unmeasured(
    model: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    examples: &[DistillExample],
    config: &DistillConfig,
) -> DistillReport {
    run_teacher_forced(model, tokenizer, examples, config, false)
}

pub fn encode_example_tokens(
    tokenizer: &CodeTokenizer,
    prompt_tokens: &[u32],
    response_text: &str,
) -> Option<DistillExample> {
    let prompt: Vec<u32> = prompt_tokens
        .iter()
        .copied()
        .take(CONTEXT_TOKEN_LIMIT)
        .collect();
    let response: Vec<u32> = tokenizer.encode(response_text);
    if prompt.is_empty() || response.is_empty() {
        return None;
    }
    Some(DistillExample {
        prompt,
        response,
        weight: 1,
    })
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
    encode_example_tokens(tokenizer, &prompt, response_text)
}

#[cfg(test)]
#[path = "brain_distill_tests.rs"]
mod tests;
