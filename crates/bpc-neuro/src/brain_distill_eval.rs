use crate::brain_distill::DistillExample;
use crate::brain_model::BrainModel;
use crate::brain_model_logits::full_token_logits;
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::gpu_token_logits::GpuTokenLogits;
use crate::u32_to_usize;

const MAX_PROMPT_TOKENS: usize = 192;

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub struct EvalStats {
    pub targets: usize,
    pub correct: usize,
    pub loss_milli: i64,
}

pub enum LogitSource<'a> {
    Gpu(GpuTokenLogits),
    Cpu(&'a BrainModel),
}

impl<'a> LogitSource<'a> {
    pub fn new(model: &'a BrainModel, vocab: usize) -> Self {
        let neurons = model.shape.neurons;
        if neurons == vocab && neurons > 0 {
            let layer_ids = model.response_layers();
            let layers: Vec<&[i8]> = layer_ids
                .iter()
                .map(|layer| model.layer(*layer))
                .collect();
            if let Ok(gpu) = GpuTokenLogits::new_layered(neurons, vocab, &layers) {
                return Self::Gpu(gpu);
            }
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

    pub fn row(&self, token: u32, position: usize, vocab: usize) -> Vec<i64> {
        match self {
            Self::Gpu(gpu) => gpu
                .token_logits(token, position)
                .unwrap_or_else(|_| vec![0_i64; vocab]),
            Self::Cpu(model) => cpu_row(model, token, position, vocab),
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

fn evaluate_example(
    source: &LogitSource<'_>,
    example: &DistillExample,
    vocab: usize,
    margin: i64,
    stats: &mut EvalStats,
) {
    if vocab == 0 {
        return;
    }
    let mut logits = source.base(&example.prompt, vocab);
    if logits.len() != vocab {
        return;
    }
    let rows = source.rows_for(&example.response, example.prompt.len(), vocab);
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
        advance(&mut logits, row);
    }
}

pub fn evaluate(
    model: &BrainModel,
    vocab: usize,
    examples: &[DistillExample],
    margin: i64,
) -> EvalStats {
    let source = LogitSource::new(model, vocab);
    let mut stats = EvalStats::default();
    for example in examples {
        evaluate_example(&source, example, vocab, margin, &mut stats);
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
