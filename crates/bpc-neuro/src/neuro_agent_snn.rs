use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::compiler_axes::{
    AXIS_CONTRACT, AXIS_EXPECTED_TYPE, AXIS_INTERVAL, AXIS_OWNERSHIP, AXIS_STRICT_RULES,
    AXIS_SYNTAX_DEPTH, AXIS_VAULT, CompilerAxes, hash_text,
};
use crate::decoder_guard::{Contract, header_text, merge_language, parse_contract};
use crate::gpu_token_logits::GpuTokenLogits;
use crate::spiking_attention::{
    AttentionConfig, AttentionState, KV_DIM, SpikingAttention, hash_word, pack_event,
};
use crate::spiking_attention_cpu::run_cpu_reference;
use crate::verify_pool_types::CodeLanguage;
#[cfg(test)]
use crate::u32_to_usize;
use crate::usize_to_u32;
use rayon::prelude::*;
use step::decode_one;

#[path = "neuro_agent_snn_step.rs"]
mod step;
#[path = "neuro_agent_snn_types.rs"]
mod neuro_agent_snn_types;
#[path = "neuro_agent_snn_grammar.rs"]
mod grammar;
#[path = "neuro_agent_snn_full.rs"]
mod full;
#[path = "neuro_agent_snn_full_beam.rs"]
mod full_beam;
#[path = "neuro_agent_snn_full_mcts.rs"]
mod full_mcts;
#[path = "neuro_agent_snn_batch.rs"]
mod batch;

pub fn exploration_scale() -> i64 {
    batch::exploration_scale()
}

pub fn set_exploration_scale(scale: i64) {
    batch::set_exploration_scale(scale);
}

pub fn bump_exploration_scale(step: i64) {
    batch::bump_exploration_scale(step);
}

pub const DECODE_MAX_TOKENS: usize = 48;
const MAX_ATTENTION_STEPS: usize = 512;

pub struct DecodeRequest<'a> {
    pub language: CodeLanguage,
    pub signature: &'a str,
    pub task: &'a str,
    pub feedback: &'a str,
    pub vault_context: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Header,
    Body,
    Expr,
    AfterOperand,
    Done,
}

struct Beam {
    tokens: Vec<u32>,
    prefix_len: usize,
    text: String,
    used: Vec<bool>,
    phase: Phase,
    axes: CompilerAxes,
    last_kind: u8,
    kv: AttentionState,
    logits: Option<Vec<i64>>,
    cached_tokens: usize,
}

struct DecodeContext<'a> {
    brain: &'a BrainModel,
    tokenizer: &'a CodeTokenizer,
    state: &'a AttentionState,
    contract: &'a Contract,
    language: CodeLanguage,
    prompt_text: &'a str,
    prefix_tokens: &'a [u32],
    task_text: &'a str,
    batch_index: usize,
    seed: u32,
    temperature_milli: i64,
    token_logits: Option<&'a GpuTokenLogits>,
    prefix_logits: Option<&'a [i64]>,
}

impl Beam {
    fn new(tokens: Vec<u32>, text: String, contract: &Contract, kv: AttentionState) -> Self {
        let prefix_len = tokens.len();
        Self {
            tokens,
            prefix_len,
            text,
            used: vec![false; contract.params.len()],
            phase: Phase::Header,
            axes: CompilerAxes::new(&contract.return_type),
            last_kind: 0,
            kv,
            logits: None,
            cached_tokens: 0,
        }
    }

    fn generated(&self) -> &[u32] {
        self.tokens.get(self.prefix_len..).unwrap_or(&[])
    }
}

fn header_of(signature: &str, language: CodeLanguage) -> String {
    let clean = header_text(signature);
    if clean.contains("fn ") {
        clean
    } else {
        match language {
            CodeLanguage::Rust => "pub fn solution() -> i64".to_owned(),
            CodeLanguage::BPlus => "fn solution() -> i64".to_owned(),
        }
    }
}

fn axis_of(piece: &str) -> usize {
    let trimmed = piece.trim();
    if matches!(
        trimmed,
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "f32" | "f64" | "bool"
            | "string" | "Global"
    ) {
        return AXIS_EXPECTED_TYPE;
    }
    if trimmed.parse::<i64>().is_ok() || matches!(trimmed, "+" | "-" | "*" | "/" | "==") {
        return AXIS_INTERVAL;
    }
    if trimmed.contains('*') || trimmed.contains('&') || trimmed.contains("Global") {
        return AXIS_OWNERSHIP;
    }
    if trimmed.starts_with("E0") {
        return AXIS_STRICT_RULES;
    }
    if trimmed == "{" || trimmed == "}" || trimmed == "(" || trimmed == ")" {
        return AXIS_SYNTAX_DEPTH;
    }
    if trimmed.is_empty() {
        return AXIS_CONTRACT;
    }
    AXIS_CONTRACT
}

fn prompt_events(
    tokenizer: &CodeTokenizer,
    request: &DecodeRequest<'_>,
    prompt_text: &str,
) -> Vec<u32> {
    let mut events = Vec::new();
    let mut push_tokens = |text: &str, vault_axis: bool| {
        for token in tokenizer.encode(text) {
            if events.len() >= MAX_ATTENTION_STEPS {
                break;
            }
            let piece = tokenizer.token_str(token).unwrap_or("");
            let axis = if vault_axis {
                AXIS_VAULT
            } else {
                axis_of(piece)
            };
            events.push(pack_event(axis, token));
        }
    };
    push_tokens(prompt_text, false);
    push_tokens(request.task, false);
    push_tokens(request.feedback, false);
    push_tokens(request.vault_context, true);
    events
}

fn attention_seed(
    attention: Option<&SpikingAttention>,
    events: &[u32],
    batch: usize,
) -> (String, AttentionState) {
    if events.is_empty() {
        return (
            "cpu-reference".to_owned(),
            AttentionState::zero(batch, KV_DIM),
        );
    }
    let repeated: Vec<u32> = (0..batch).flat_map(|_| events.iter().copied()).collect();
    let Ok(config) = AttentionConfig::new(batch, events.len(), KV_DIM) else {
        return (
            "cpu-reference".to_owned(),
            AttentionState::zero(batch, KV_DIM),
        );
    };
    if let Some(gpu) = attention
        && let Ok(state) = gpu.run(&config, &repeated)
    {
        return ("gpu-wgpu".to_owned(), state);
    }
    run_cpu_reference(&config, &repeated).map_or_else(
        |_| (
            "cpu-reference".to_owned(),
            AttentionState::zero(batch, KV_DIM),
        ),
        |state| ("cpu-reference".to_owned(), state),
    )
}

fn gpu_token_logits_for(
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
) -> Option<std::sync::Arc<GpuTokenLogits>> {
    crate::gpu_resident::token_logits(brain, tokenizer.len())
}

pub fn decode_batch(
    attention: Option<&SpikingAttention>,
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
    request: &DecodeRequest<'_>,
    batch: usize,
    salt: usize,
) -> (String, Vec<String>) {
    let batch = batch.clamp(1, crate::spiking_attention::MAX_ATTN_BATCH);
    let header = header_of(request.signature, request.language);
    let prompt_text = format!("{header} ");
    let prefix_text = format!("{prompt_text}{} {} {}", request.task, request.feedback, request.vault_context);
    let enc_start = std::time::Instant::now();
    let prefix_tokens: Vec<u32> = crate::neuro_agent_setup_cache::prefix_tokens(&prefix_text, tokenizer, MAX_ATTENTION_STEPS);
    let enc_ms = enc_start.elapsed().as_millis();
    let seed_start = std::time::Instant::now();
    let contract = merge_language(parse_contract(request.signature), request.language);
    let events_key = format!(
        "{prompt_text}\u{1}{}\u{1}{}\u{1}{}",
        request.task, request.feedback, request.vault_context
    );
    let events = crate::neuro_agent_setup_cache::cached_events(
        &events_key,
        MAX_ATTENTION_STEPS,
        || prompt_events(tokenizer, request, &prompt_text),
    );
    let (backend, state) = attention_seed(attention, &events, batch);
    let seed_ms = seed_start.elapsed().as_millis();
    let trace = crate::neuro_agent_origin::bench_trace();
    let engine_start = std::time::Instant::now();
    let gpu_logits = if attention.is_some() {
        gpu_token_logits_for(brain, tokenizer)
    } else {
        None
    };
    let engine_ms = engine_start.elapsed().as_millis();
    let token_logits = gpu_logits.as_deref();
    let prefix_start = std::time::Instant::now();
    let prefix_logits = token_logits.and_then(|gpu| gpu.logits(&prefix_tokens).ok());
    let prefix_ms = prefix_start.elapsed().as_millis();
    if trace {
        eprintln!(
            "timing decode_setup prefix_tokens={} enc_ms={enc_ms} seed_ms={seed_ms} engine_ms={engine_ms} prefix_ms={prefix_ms}",
            prefix_tokens.len()
        );
    }
    if let (Some(gpu), Some(base)) = (token_logits, prefix_logits.as_deref())
        && batch >= 8
    {
        let input = batch::BatchInput {
            gpu, attention_state: &state, brain, tokenizer, request, header: &header,
            prompt_text: &prompt_text, prefix_tokens: &prefix_tokens, contract: &contract,
            batch, salt, base_logits: base,
        };
        if let Some(sources) = batch::decode_batch_gpu(&input) {
            return (backend, sources);
        }
    }
    let full_request = full::FullRequest {
        brain,
        tokenizer,
        language: request.language,
        signature: request.signature,
        gpu: token_logits,
        prompt_logits: prefix_logits.as_deref(),
        prompt_tokens: &prefix_tokens,
    };
    let header_hash = hash_text(&header);
    let task_hash = hash_text(request.task);
    let sources: Vec<String> = (0..batch)
        .into_par_iter()
        .map(|index| {
            let seed = hash_word(
                usize_to_u32(salt)
                    .wrapping_add(usize_to_u32(index).wrapping_mul(2_654_435_761))
                    .wrapping_add(header_hash)
                    .wrapping_add(task_hash),
            );
            if index % 2 == 0 {
                full::decode_full(&full_request, index / 2, seed)
            } else {
                let context = DecodeContext {
                    brain,
                    tokenizer,
                    state: &state,
                    contract: &contract,
                    language: request.language,
                    prompt_text: &prompt_text,
                    prefix_tokens: &prefix_tokens,
                    task_text: request.task,
                    batch_index: index,
                    seed,
                    temperature_milli: [150_i64, 750, 1350, 1950][index % 4],
                    token_logits,
                    prefix_logits: prefix_logits.as_deref(),
                };
                decode_one(&context)
            }
        })
        .collect();
    (backend, sources)
}

#[cfg(test)]
pub fn decode_single(brain: &BrainModel, tokenizer: &CodeTokenizer, request: &DecodeRequest<'_>, seed: u32) -> String {
    decode_batch(None, brain, tokenizer, request, 2, u32_to_usize(seed) % 1_000_000).1.into_iter().nth(1).unwrap_or_default()
}
