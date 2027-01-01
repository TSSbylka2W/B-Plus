use super::step::choose_with_logits;
use super::{Beam, DECODE_MAX_TOKENS, DecodeContext, DecodeRequest, Phase};
use crate::brain_model::BrainModel;
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::code_tokenizer::CodeTokenizer;
use crate::compiler_axes::{CompilerAxes, hash_text};
use crate::decoder_guard::Contract;
use crate::gpu_token_logits::GpuTokenLogits;
use crate::spiking_attention::{AttentionState, hash_word};
use crate::usize_to_u32;
use crate::verify_pool_types::CodeLanguage;

pub(super) struct BatchInput<'a> {
    pub(super) gpu: &'a GpuTokenLogits,
    pub(super) attention_state: &'a AttentionState,
    pub(super) brain: &'a BrainModel,
    pub(super) tokenizer: &'a CodeTokenizer,
    pub(super) request: &'a DecodeRequest<'a>,
    pub(super) header: &'a str,
    pub(super) prompt_text: &'a str,
    pub(super) prefix_tokens: &'a [u32],
    pub(super) contract: &'a Contract,
    pub(super) batch: usize,
    pub(super) salt: usize,
    pub(super) base_logits: &'a [i64],
}

fn add_row(logits: &mut [i64], row: &[i64], sign: i64) {
    for (slot, value) in logits.iter_mut().zip(row.iter()) {
        *slot = slot.saturating_add(value.saturating_mul(sign));
    }
}

fn seed_of(index: usize, salt: usize, header_hash: u32, task_hash: u32) -> u32 {
    hash_word(
        usize_to_u32(salt)
            .wrapping_add(usize_to_u32(index).wrapping_mul(2_654_435_761))
            .wrapping_add(header_hash)
            .wrapping_add(task_hash),
    )
}

fn finish_text(beam: &Beam, language: CodeLanguage) -> String {
    let mut text = beam.text.clone();
    if language == CodeLanguage::Rust {
        text = text.replace("return ", "    ");
    }
    if beam.phase != Phase::Done && !text.ends_with('}') {
        text.push_str("\n}\n");
    } else if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn build_beams(input: &BatchInput<'_>) -> (Vec<Beam>, Vec<u32>) {
    let header_hash = hash_text(input.header);
    let task_hash = hash_text(input.request.task);
    let mut beams = Vec::with_capacity(input.batch);
    let mut seeds = Vec::with_capacity(input.batch);
    for index in 0..input.batch {
        let seed = seed_of(index, input.salt, header_hash, task_hash);
        seeds.push(seed);
        let mut beam = Beam::new(
            input.prefix_tokens.to_vec(),
            input.prompt_text.to_owned(),
            input.contract,
            input.attention_state.row(index),
        );
        beam.axes = CompilerAxes::from_signature(input.prompt_text, input.request.task);
        beam.logits = Some(input.base_logits.to_vec());
        beam.cached_tokens = input.prefix_tokens.len();
        beams.push(beam);
    }
    (beams, seeds)
}

fn lane_temperature(index: usize, batch: usize) -> i64 {
    let low = (batch / 16).max(1);
    let mid = (batch / 2).max(low);
    let high = (batch * 3 / 4).max(mid);
    if index < low {
        120
    } else if index < mid {
        1000
    } else if index < high {
        3000
    } else {
        7000
    }
}

fn choose_all(
    input: &BatchInput<'_>,
    beams: &mut [Beam],
    seeds: &[u32],
    step: usize,
) -> Vec<bool> {
    let total = beams.len();
    let mut advanced = vec![false; total];
    for index in 0..total {
        let beam = &mut beams[index];
        if beam.phase == Phase::Done {
            continue;
        }
        let context = DecodeContext {
            brain: input.brain,
            tokenizer: input.tokenizer,
            state: input.attention_state,
            contract: input.contract,
            language: input.request.language,
            prompt_text: input.prompt_text,
            prefix_tokens: input.prefix_tokens,
            task_text: input.request.task,
            batch_index: index,
            seed: seeds.get(index).copied().unwrap_or(0),
            temperature_milli: lane_temperature(index, total),
            token_logits: None,
            prefix_logits: None,
        };
        let logits = beam.logits.take().unwrap_or_default();
        advanced[index] = choose_with_logits(&context, beam, &logits, step);
        beam.logits = Some(logits);
    }
    advanced
}

fn row_index(token: u32, position: usize, neurons: u32) -> u32 {
    token
        .wrapping_add(usize_to_u32(position))
        .wrapping_rem(neurons.max(1))
}

fn collect_rows(
    beams: &[Beam],
    advanced: &[bool],
    neurons: u32,
) -> (Vec<u32>, Vec<(usize, usize)>) {
    let mut rows = Vec::new();
    let mut plan = Vec::with_capacity(beams.len());
    for (index, beam) in beams.iter().enumerate() {
        if advanced.get(index).copied() != Some(true) {
            plan.push((0, 0));
            continue;
        }
        let start = beam.cached_tokens;
        let mut added = 0_usize;
        let mut expired = 0_usize;
        for position in start..beam.tokens.len() {
            let Some(&token) = beam.tokens.get(position) else {
                break;
            };
            rows.push(row_index(token, position, neurons));
            added = added.saturating_add(1);
            if position >= CONTEXT_TOKEN_LIMIT {
                let old_position = position.saturating_sub(CONTEXT_TOKEN_LIMIT);
                if let Some(&old) = beam.tokens.get(old_position) {
                    rows.push(row_index(old, old_position, neurons));
                    expired = expired.saturating_add(1);
                }
            }
        }
        plan.push((added, expired));
    }
    (rows, plan)
}

fn apply_rows(beams: &mut [Beam], plan: &[(usize, usize)], computed: &[Vec<i64>]) -> bool {
    let mut cursor = 0_usize;
    for (index, &(added, expired)) in plan.iter().enumerate() {
        let Some(beam) = beams.get_mut(index) else {
            return false;
        };
        let Some(logits) = beam.logits.as_mut() else {
            return false;
        };
        for _ in 0..added {
            let Some(row) = computed.get(cursor) else {
                return false;
            };
            add_row(logits, row, 1);
            cursor = cursor.saturating_add(1);
        }
        for _ in 0..expired {
            let Some(row) = computed.get(cursor) else {
                return false;
            };
            add_row(logits, row, -1);
            cursor = cursor.saturating_add(1);
        }
        beam.cached_tokens = beam.tokens.len();
    }
    true
}

pub(super) fn decode_batch_gpu(input: &BatchInput<'_>) -> Option<Vec<String>> {
    if input.base_logits.len() != input.tokenizer.len() || input.tokenizer.is_empty() {
        return None;
    }
    let neurons = usize_to_u32(input.brain.shape.neurons);
    let (mut beams, seeds) = build_beams(input);
    for step in 0..DECODE_MAX_TOKENS {
        let advanced = choose_all(input, &mut beams, &seeds, step);
        if !advanced.iter().any(|&flag| flag) {
            break;
        }
        let (rows, plan) = collect_rows(&beams, &advanced, neurons);
        if rows.is_empty() {
            continue;
        }
        let computed = input.gpu.rows_batch(&rows).ok()?;
        if !apply_rows(&mut beams, &plan, &computed) {
            return None;
        }
    }
    Some(
        beams
            .iter()
            .map(|beam| finish_text(beam, input.request.language))
            .collect(),
    )
}
