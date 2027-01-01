use crate::brain_distill::DistillExample;
use crate::brain_model::BrainModel;
use crate::brain_model_logits::full_token_logits;
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::gpu_token_logits::GpuTokenLogits;
use crate::u32_to_usize;
use std::sync::Arc;

const MAX_PROMPT_TOKENS: usize = 192;

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub struct EvalStats {
    pub targets: usize,
    pub correct: usize,
    pub loss_milli: i64,
}

#[derive(Default)]
pub struct BatchLogits {
    pub bases: Vec<Vec<i64>>,
    pub rows: Vec<Vec<Vec<i64>>>,
}

pub enum LogitSource<'a> {
    Gpu(Arc<GpuTokenLogits>),
    Cpu(&'a BrainModel),
}

impl<'a> LogitSource<'a> {
    pub fn new(model: &'a BrainModel, vocab: usize) -> Self {
        if let Some(gpu) = crate::gpu_resident::token_logits(model, vocab) {
            return Self::Gpu(gpu);
        }
        Self::Cpu(model)
    }

    pub fn base(&self, tokens: &[u32], vocab: usize) -> Vec<i64> {
        match self {
            Self::Gpu(gpu) => gpu
                .logits(tokens)
                .unwrap_or_else(|_| vec![0_i64; vocab]),
            Self::Cpu(model) => full_token_logits(model, tokens, vocab),
        }
    }

    pub fn rows_for(
        &self,
        tokens: &[u32],
        start_position: usize,
        vocab: usize,
    ) -> Vec<Vec<i64>> {
        if tokens.is_empty() {
            return Vec::new();
        }
        match self {
            Self::Gpu(gpu) => gpu.token_rows_batch(tokens, start_position).unwrap_or_else(|_| {
                tokens.iter().map(|_| vec![0_i64; vocab]).collect()
            }),
            Self::Cpu(model) => tokens
                .iter()
                .enumerate()
                .map(|(offset, &token)| {
                    cpu_row(
                        model,
                        token,
                        start_position.saturating_add(offset),
                        vocab,
                    )
                })
                .collect(),
        }
    }
}

fn add_row(target: &mut [i64], row: &[i64]) {
    for (slot, value) in target.iter_mut().zip(row.iter()) {
        *slot = slot.saturating_add(*value);
    }
}

fn row_index(token: u32, position: usize, neurons: u32) -> u32 {
    token
        .wrapping_add(crate::usize_to_u32(position))
        .wrapping_rem(neurons.max(1))
}

fn gather_gpu(
    gpu: &GpuTokenLogits,
    neurons: usize,
    vocab: usize,
    examples: &[DistillExample],
) -> Option<BatchLogits> {
    let neurons_u32 = crate::usize_to_u32(neurons).max(1);
    let mut rows: Vec<u32> = Vec::new();
    let mut spans: Vec<(usize, usize)> = Vec::with_capacity(examples.len());
    for example in examples {
        let start = rows.len();
        for (position, &token) in example.prompt.iter().enumerate() {
            rows.push(row_index(token, position, neurons_u32));
        }
        let response_start = rows.len();
        for (offset, &token) in example.response.iter().enumerate() {
            let position = example.prompt.len().saturating_add(offset);
            rows.push(row_index(token, position, neurons_u32));
        }
        spans.push((start, response_start));
    }
    let computed = gpu.rows_batch(&rows).ok()?;
    let mut bases = Vec::with_capacity(examples.len());
    let mut out_rows = Vec::with_capacity(examples.len());
    for (example, (start, response_start)) in examples.iter().zip(spans) {
        let mut base = vec![0_i64; vocab];
        if let Some(prompt_rows) = computed.get(start..response_start) {
            for row in prompt_rows {
                add_row(&mut base, row);
            }
        }
        let end = response_start.saturating_add(example.response.len());
        out_rows.push(computed.get(response_start..end).unwrap_or(&[]).to_vec());
        bases.push(base);
    }
    Some(BatchLogits {
        bases,
        rows: out_rows,
    })
}

fn gather(
    source: &LogitSource<'_>,
    model: &BrainModel,
    vocab: usize,
    examples: &[DistillExample],
) -> BatchLogits {
    let neurons = model.shape.neurons;
    if neurons == 0 || vocab == 0 {
        return BatchLogits::default();
    }
    if let LogitSource::Gpu(gpu) = source
        && let Some(batch) = gather_gpu(gpu, neurons, vocab, examples)
    {
        return batch;
    }
    let mut bases = Vec::with_capacity(examples.len());
    let mut rows = Vec::with_capacity(examples.len());
    for example in examples {
        bases.push(source.base(&example.prompt, vocab));
        rows.push(source.rows_for(&example.response, example.prompt.len(), vocab));
    }
    BatchLogits { bases, rows }
}

pub fn batch_logits(model: &BrainModel, vocab: usize, examples: &[DistillExample]) -> BatchLogits {
    let source = LogitSource::new(model, vocab);
    gather(&source, model, vocab, examples)
}

fn cpu_row(model: &BrainModel, token: u32, position: usize, vocab: usize) -> Vec<i64> {
    let n = model.shape.neurons;
    if n == 0 || vocab == 0 {
        return vec![0_i64; vocab];
    }
    let pre = u32_to_usize(token).wrapping_add(position) % n;
    let mut out = vec![0_i64; vocab];
    for layer in model.response_layers() {
        let base = layer.saturating_mul(n).saturating_mul(n);
        let row_start = base.saturating_add(pre.saturating_mul(n));
        let Some(row) = model.weights.get(row_start..row_start.saturating_add(n)) else {
            continue;
        };
        for (index, slot) in out.iter_mut().enumerate() {
            if let Some(&weight) = row.get(index % n) {
                *slot = slot.saturating_add(i64::from(weight));
            }
        }
    }
    out
}

pub fn best_other(logits: &[i64], target: u32) -> (usize, i64) {
    let target_index = u32_to_usize(target);
    let mut best = 0_usize;
    let mut best_value = i64::MIN;
    for (index, &value) in logits.iter().enumerate() {
        if index == target_index {
            continue;
        }
        if value > best_value {
            best_value = value;
            best = index;
        }
    }
    (best, best_value)
}

pub fn advance(logits: &mut [i64], row: Vec<i64>) {
    for (slot, delta) in logits.iter_mut().zip(row) {
        *slot = slot.saturating_add(delta);
    }
}

pub fn pre_key(token: u32, position: usize, neurons: usize) -> usize {
    u32_to_usize(token).wrapping_add(position) % neurons
}

pub fn prepare_examples(
    examples: &[DistillExample],
    vocab: usize,
) -> Vec<DistillExample> {
    let response_limit = CONTEXT_TOKEN_LIMIT
        .saturating_sub(MAX_PROMPT_TOKENS)
        .max(1);
    examples
        .iter()
        .filter_map(|example| prepare_example(example, vocab, response_limit))
        .collect()
}

fn prepare_example(
    example: &DistillExample,
    vocab: usize,
    response_limit: usize,
) -> Option<DistillExample> {
    let response: Vec<u32> = example
        .response
        .iter()
        .copied()
        .take(response_limit)
        .collect();
    if response.is_empty() {
        return None;
    }
    let prompt_limit = CONTEXT_TOKEN_LIMIT.saturating_sub(response.len());
    let prompt: Vec<u32> = example
        .prompt
        .iter()
        .copied()
        .take(prompt_limit.min(MAX_PROMPT_TOKENS))
        .collect();
    if prompt.is_empty() {
        return None;
    }
    if prompt
        .iter()
        .chain(response.iter())
        .any(|token| u32_to_usize(*token) >= vocab)
    {
        return None;
    }
    Some(DistillExample { prompt, response })
}

fn evaluate_with(
    batch: &BatchLogits,
    examples: &[DistillExample],
    vocab: usize,
    margin: i64,
) -> EvalStats {
    let mut stats = EvalStats::default();
    if vocab == 0 {
        return stats;
    }
    for (index, example) in examples.iter().enumerate() {
        let Some(base) = batch.bases.get(index) else {
            continue;
        };
        let Some(rows) = batch.rows.get(index) else {
            continue;
        };
        if base.len() != vocab {
            continue;
        }
        let mut logits = base.clone();
        for (&target, row) in example.response.iter().zip(rows) {
            let target_index = u32_to_usize(target);
            let Some(&target_logit) = logits.get(target_index) else {
                break;
            };
            let (_, other_logit) = best_other(&logits, target);
            let mut best_index = 0_usize;
            let mut best_value = i64::MIN;
            for (slot, &value) in logits.iter().enumerate() {
                if value > best_value {
                    best_value = value;
                    best_index = slot;
                }
            }
            stats.targets = stats.targets.saturating_add(1);
            if best_index == target_index {
                stats.correct = stats.correct.saturating_add(1);
            }
            let gap = target_logit.saturating_sub(other_logit);
            let deficit = margin.saturating_sub(gap).max(0);
            stats.loss_milli = stats.loss_milli.saturating_add(deficit);
            advance(&mut logits, row.clone());
        }
    }
    if stats.targets == 0 {
        return EvalStats::default();
    }
    let divisor = i64::try_from(stats.targets).unwrap_or(1);
    let loss = stats.loss_milli.saturating_mul(1000).checked_div(divisor);
    EvalStats {
        loss_milli: loss.unwrap_or(0),
        ..stats
    }
}

pub fn evaluate(
    model: &BrainModel,
    vocab: usize,
    examples: &[DistillExample],
    margin: i64,
) -> EvalStats {
    let batch = batch_logits(model, vocab, examples);
    evaluate_with(&batch, examples, vocab, margin)
}
