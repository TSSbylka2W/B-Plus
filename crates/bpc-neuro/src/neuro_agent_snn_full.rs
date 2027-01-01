use crate::brain_model::BrainModel;
use crate::brain_model_logits::full_token_logits;
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::code_tokenizer::CodeTokenizer;
use crate::decoder_guard::header_text;
use crate::gpu_token_logits::GpuTokenLogits;
use crate::neuro_agent_signature::{matches, struct_name};
use crate::spiking_attention::hash_word;
use crate::u32_to_usize;
use crate::usize_to_u32;
use crate::verify_pool_types::CodeLanguage;
use crate::verify_rust::check_rust_syntax;

use super::full_beam::beam_decode;
use super::full_mcts::mcts_decode;

pub(super) const MAX_FULL_TOKENS: usize = 360;
const SECONDARY_TOKENS: usize = 192;

pub(super) struct LogitView<'a> {
    brain: &'a BrainModel,
    gpu: Option<&'a GpuTokenLogits>,
    pub(super) vocab: usize,
}

impl LogitView<'_> {
    pub(super) fn base(&self, tokens: &[u32]) -> Vec<i64> {
        if let Some(gpu) = self.gpu
            && let Ok(values) = gpu.logits(tokens)
            && values.len() == self.vocab
        {
            return values;
        }
        full_token_logits(self.brain, tokens, self.vocab)
    }

    pub(super) fn row(&self, token: u32, position: usize) -> Vec<i64> {
        if let Some(gpu) = self.gpu
            && let Ok(values) = gpu.token_logits(token, position)
            && values.len() == self.vocab
        {
            return values;
        }
        cpu_row(self.brain, token, position, self.vocab)
    }
}

fn cpu_row(model: &BrainModel, token: u32, position: usize, vocab: usize) -> Vec<i64> {
    let n = model.shape.neurons;
    let mut out = vec![0_i64; vocab];
    if n == 0 || vocab == 0 {
        return out;
    }
    let pre = u32_to_usize(token).wrapping_add(position) % n;
    let cells = n.saturating_mul(n);
    for layer in model.response_layers() {
        let row_start = layer
            .saturating_mul(cells)
            .saturating_add(pre.saturating_mul(n));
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

#[derive(Clone)]
pub(super) struct GenState {
    pub(super) text: String,
    pub(super) context: Vec<u32>,
    pub(super) logits: Vec<i64>,
    pub(super) score: i64,
    pub(super) steps: usize,
}

impl GenState {
    pub(super) fn new(prompt: &[u32], logits: Vec<i64>) -> Self {
        Self {
            text: String::new(),
            context: prompt.to_vec(),
            logits,
            score: 0,
            steps: 0,
        }
    }

    pub(super) fn generated(&self) -> &[u32] {
        let start = self.context.len().saturating_sub(self.steps);
        self.context.get(start..).unwrap_or(&[])
    }
}

pub(super) struct FullDecode<'a> {
    pub(super) view: LogitView<'a>,
    pub(super) tokenizer: &'a CodeTokenizer,
    pub(super) signature: &'a str,
    pub(super) language: CodeLanguage,
    pub(super) seed: u32,
    pub(super) header: &'a str,
}

pub(super) struct FullRequest<'a> {
    pub(super) brain: &'a BrainModel,
    pub(super) tokenizer: &'a CodeTokenizer,
    pub(super) language: CodeLanguage,
    pub(super) signature: &'a str,
    pub(super) gpu: Option<&'a GpuTokenLogits>,
    pub(super) prompt_logits: Option<&'a [i64]>,
    pub(super) prompt_tokens: &'a [u32],
}

fn add_row(logits: &mut [i64], row: &[i64], sign: i64) {
    for (slot, value) in logits.iter_mut().zip(row.iter()) {
        *slot = slot.saturating_add(value.saturating_mul(sign));
    }
}

pub(super) fn advance_state(
    view: &LogitView<'_>,
    state: &mut GenState,
    token: u32,
    piece: &str,
    gain: i64,
) {
    let position = state.context.len();
    let row = view.row(token, position);
    add_row(&mut state.logits, &row, 1);
    if position >= CONTEXT_TOKEN_LIMIT {
        let expired_position = position - CONTEXT_TOKEN_LIMIT;
        if let Some(&expired) = state.context.get(expired_position) {
            let old = view.row(expired, expired_position);
            add_row(&mut state.logits, &old, -1);
        }
    }
    state.context.push(token);
    state.text.push_str(piece);
    state.score = state.score.saturating_add(gain);
    state.steps = state.steps.saturating_add(1);
}

pub(super) fn token_noise(seed: u32, step: usize, token: u32, temperature: i64) -> i64 {
    if temperature <= 0 {
        return 0;
    }
    let mixed =
        seed ^ token.wrapping_mul(2_654_435_761) ^ usize_to_u32(step).wrapping_mul(0x9e37_79b9);
    let unit = i64::from(hash_word(mixed) & 0xFFFF);
    unit.saturating_sub(32_768).saturating_mul(temperature) / 32_768
}

pub(super) fn usable_piece(tokenizer: &CodeTokenizer, id: u32) -> Option<&str> {
    if id < 8 {
        return None;
    }
    let piece = tokenizer.token_str(id)?;
    if piece.is_empty() || piece.starts_with("<unused_") || piece.starts_with("<byte_") {
        return None;
    }
    Some(piece)
}

pub(super) fn complete_source(text: &str, signature: &str) -> bool {
    if !text.trim_end().ends_with('}') {
        return false;
    }
    if struct_name(signature).is_some() && !text.contains("impl ") {
        return false;
    }
    if !matches(text, signature) {
        return false;
    }
    check_rust_syntax(text).is_empty()
}

pub(super) fn pick_result(states: Vec<GenState>, signature: &str) -> String {
    let mut completed: Vec<GenState> = states
        .iter()
        .filter(|state| complete_source(&state.text, signature))
        .cloned()
        .collect();
    completed.sort_by_key(|state| std::cmp::Reverse(state.score));
    if let Some(best) = completed.into_iter().next() {
        return best.text;
    }
    let mut ranked = states;
    ranked.sort_by(|left, right| {
        right
            .steps
            .cmp(&left.steps)
            .then_with(|| right.score.cmp(&left.score))
    });
    ranked
        .into_iter()
        .next()
        .map_or_else(String::new, |state| state.text)
}

pub(super) fn decode_full(request: &FullRequest<'_>, variant: usize, seed: u32) -> String {
    let vocab = request.tokenizer.len();
    let view = LogitView {
        brain: request.brain,
        gpu: request.gpu,
        vocab,
    };
    let base = match request.prompt_logits {
        Some(values) if values.len() == vocab => values.to_vec(),
        _ => view.base(request.prompt_tokens),
    };
    let header = header_text(request.signature);
    let mut initial = GenState::new(request.prompt_tokens, base);
    initial.text = format!("{header} ");
    let ctx = FullDecode {
        view,
        tokenizer: request.tokenizer,
        signature: request.signature,
        language: request.language,
        seed,
        header: &header,
    };
    let text = match variant % 4 {
        0 => beam_decode(&ctx, initial, 1, MAX_FULL_TOKENS, 0),
        1 => beam_decode(&ctx, initial, 2, SECONDARY_TOKENS, 96),
        2 => mcts_decode(&ctx, initial, SECONDARY_TOKENS / 2, 80),
        _ => beam_decode(&ctx, initial, 1, SECONDARY_TOKENS / 2, 64),
    };
    if text.is_empty() || text.ends_with('\n') {
        text
    } else {
        format!("{text}\n")
    }
}
