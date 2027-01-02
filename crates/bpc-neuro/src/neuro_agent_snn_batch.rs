use super::step::choose_with_logits;
use super::{Beam, DecodeContext, DecodeRequest, Phase, decode_max_tokens};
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

pub(super) fn seed_of(index: usize, salt: usize, header_hash: u32, task_hash: u32) -> u32 {
    hash_word(
        usize_to_u32(salt)
            .wrapping_add(usize_to_u32(index).wrapping_mul(2_654_435_761))
            .wrapping_add(header_hash)
            .wrapping_add(task_hash),
    )
}

pub(super) fn finish_text(beam: &Beam, language: CodeLanguage) -> String {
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

static EXPLORE_SCALE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(1000);

pub fn exploration_scale() -> i64 {
    EXPLORE_SCALE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_exploration_scale(scale: i64) {
    EXPLORE_SCALE.store(scale.clamp(500, 8000), std::sync::atomic::Ordering::Relaxed);
}

pub fn bump_exploration_scale(step: i64) {
    let current = exploration_scale();
    set_exploration_scale(current.saturating_add(step));
}

fn lane_base(index: usize, batch: usize) -> i64 {
    let low = (batch / 16).max(1);
    let mid = (batch / 2).max(low);
    let high = (batch * 3 / 4).max(mid);
    if index < low {
        500
    } else if index < mid {
        2000
    } else if index < high {
        5000
    } else {
        12000
    }
}

pub(super) fn lane_temperature_scaled(index: usize, batch: usize, scale: i64) -> i64 {
    lane_base(index, batch).saturating_mul(scale.clamp(500, 12000)) / 1000
}

pub(super) fn lane_temperature(index: usize, batch: usize) -> i64 {
    lane_temperature_scaled(index, batch, exploration_scale())
}

fn choose_all(input: &BatchInput<'_>, beams: &mut [Beam], seeds: &[u32], step: usize) -> Vec<bool> {
    use rayon::prelude::*;
    let total = beams.len();
    beams
        .par_iter_mut()
        .enumerate()
        .map(|(index, beam)| {
            if beam.phase == Phase::Done {
                return false;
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
            let advanced = choose_with_logits(&context, beam, &logits, step);
            beam.logits = Some(logits);
            advanced
        })
        .collect()
}

fn row_index(token: u32, position: usize, neurons: u32) -> u32 {
    token
        .wrapping_add(usize_to_u32(position))
        .wrapping_rem(neurons.max(1))
}

pub(super) fn collect_rows(
    beams: &[Beam],
    advanced: &[bool],
    neurons: u32,
) -> (Vec<u32>, Vec<(usize, usize, i8)>) {
    let mut rows: Vec<u32> = Vec::new();
    let mut slot_map: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    let mut ops: Vec<(usize, usize, i8)> = Vec::new();
    let slot_for =
        |row: u32, rows: &mut Vec<u32>, slot_map: &mut std::collections::HashMap<u32, usize>| {
            if let Some(&slot) = slot_map.get(&row) {
                return slot;
            }
            let slot = rows.len();
            rows.push(row);
            slot_map.insert(row, slot);
            slot
        };
    for (index, beam) in beams.iter().enumerate() {
        if advanced.get(index).copied() != Some(true) {
            continue;
        }
        let start = beam.cached_tokens;
        for position in start..beam.tokens.len() {
            let Some(&token) = beam.tokens.get(position) else {
                break;
            };
            let slot = slot_for(
                row_index(token, position, neurons),
                &mut rows,
                &mut slot_map,
            );
            ops.push((index, slot, 1));
            if position >= CONTEXT_TOKEN_LIMIT {
                let old_position = position.saturating_sub(CONTEXT_TOKEN_LIMIT);
                if let Some(&old) = beam.tokens.get(old_position) {
                    let slot = slot_for(
                        row_index(old, old_position, neurons),
                        &mut rows,
                        &mut slot_map,
                    );
                    ops.push((index, slot, -1));
                }
            }
        }
    }
    (rows, ops)
}

pub(super) fn apply_rows(
    beams: &mut [Beam],
    advanced: &[bool],
    ops: &[(usize, usize, i8)],
    computed: &[i64],
    vocab: usize,
) -> bool {
    if vocab == 0 {
        return false;
    }
    for &(index, slot, sign) in ops {
        let Some(beam) = beams.get_mut(index) else {
            return false;
        };
        let Some(logits) = beam.logits.as_mut() else {
            return false;
        };
        let start = slot.saturating_mul(vocab);
        let Some(row) = computed.get(start..start.saturating_add(vocab)) else {
            return false;
        };
        let magnitude = if sign > 0 { 1_i64 } else { -1_i64 };
        add_row(logits, row, magnitude);
    }
    for (beam, flag) in beams.iter_mut().zip(advanced.iter()) {
        if *flag {
            beam.cached_tokens = beam.tokens.len();
        }
    }
    true
}

pub(super) fn decode_batch_gpu(input: &BatchInput<'_>) -> Option<Vec<String>> {
    if input.base_logits.len() != input.tokenizer.len() || input.tokenizer.is_empty() {
        return None;
    }
    let neurons = usize_to_u32(input.brain.shape.neurons);
    let build_start = std::time::Instant::now();
    let (mut beams, seeds) = build_beams(input);
    let build_ms = build_start.elapsed().as_millis();
    let trace = crate::neuro_agent_origin::bench_trace();
    let vocab = input.tokenizer.len();
    let mut choose_ns = 0_u128;
    let mut rows_ns = 0_u128;
    let mut steps = 0_usize;
    let mut row_total = 0_usize;
    let max_tokens = decode_max_tokens();
    for step in 0..max_tokens {
        let choose_start = std::time::Instant::now();
        let advanced = choose_all(input, &mut beams, &seeds, step);
        choose_ns += choose_start.elapsed().as_nanos();
        if !advanced.iter().any(|&flag| flag) {
            break;
        }
        let (rows, ops) = collect_rows(&beams, &advanced, neurons);
        if ops.is_empty() {
            continue;
        }
        steps += 1;
        row_total += rows.len();
        let rows_start = std::time::Instant::now();
        let computed = input.gpu.rows_batch_flat(&rows).ok()?;
        rows_ns += rows_start.elapsed().as_nanos();
        if !apply_rows(&mut beams, &advanced, &ops, &computed, vocab) {
            return None;
        }
    }
    if trace {
        eprintln!(
            "timing decode_gpu steps={steps} rows={row_total} build_ms={build_ms} choose_ms={} rows_ms={} total_ms={}",
            choose_ns / 1_000_000,
            rows_ns / 1_000_000,
            build_start.elapsed().as_millis()
        );
    }
    Some(
        beams
            .iter()
            .map(|beam| finish_text(beam, input.request.language))
            .collect(),
    )
}
