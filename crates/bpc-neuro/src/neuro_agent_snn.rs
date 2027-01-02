use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::compiler_axes::{CompilerAxes, hash_text};
use crate::decoder_guard::{Contract, header_text, merge_language, parse_contract};
use crate::gpu_token_logits::GpuTokenLogits;
use crate::neuro_agent_snn_events::{attention_seed, axis_of, prompt_events};
use crate::spiking_attention::{AttentionState, SpikingAttention, hash_word};
#[cfg(test)]
use crate::u32_to_usize;
use crate::usize_to_u32;
use crate::verify_pool_types::CodeLanguage;
use rayon::prelude::*;
use step::decode_one;

#[path = "neuro_agent_snn_batch.rs"]
mod batch;
#[path = "neuro_agent_snn_full.rs"]
mod full;
#[path = "neuro_agent_snn_full_beam.rs"]
mod full_beam;
#[path = "neuro_agent_snn_full_mcts.rs"]
mod full_mcts;
#[path = "neuro_agent_snn_grammar.rs"]
mod grammar;
#[path = "neuro_agent_snn_multi.rs"]
mod multi;
#[path = "neuro_agent_snn_types.rs"]
mod neuro_agent_snn_types;
#[path = "neuro_agent_snn_step.rs"]
mod step;

pub use batch::{bump_exploration_scale, exploration_scale, set_exploration_scale};
pub use multi::{MultiItem, decode_many};

pub const DECODE_MAX_TOKENS: usize = 36;
pub(crate) const MAX_ATTENTION_STEPS: usize = 4096;

pub fn decode_max_tokens() -> usize {
    std::env::var("BPC_DECODE_MAX_TOKENS")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(DECODE_MAX_TOKENS)
        .clamp(16, 256)
}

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

pub(crate) fn header_of(signature: &str, language: CodeLanguage) -> String {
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

fn gpu_token_logits_for(
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
) -> Option<std::sync::Arc<GpuTokenLogits>> {
    crate::gpu_resident::token_logits(brain, tokenizer.len())
}

fn trace_decode_setup(
    prefix_tokens: &[u32],
    enc_ms: u128,
    seed_ms: u128,
    engine_ms: u128,
    prefix_ms: u128,
) {
    if crate::neuro_agent_origin::bench_trace() {
        eprintln!(
            "timing decode_setup prefix_tokens={} enc_ms={enc_ms} seed_ms={seed_ms} engine_ms={engine_ms} prefix_ms={prefix_ms}",
            prefix_tokens.len()
        );
    }
}

fn lane_seed(index: usize, salt: usize, header_hash: u32, task_hash: u32) -> u32 {
    hash_word(
        usize_to_u32(salt)
            .wrapping_add(usize_to_u32(index).wrapping_mul(2_654_435_761))
            .wrapping_add(header_hash)
            .wrapping_add(task_hash),
    )
}

fn lane_temperature(index: usize) -> i64 {
    [150_i64, 750, 1350, 1950][index % 4].saturating_mul(batch::exploration_scale()) / 1000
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
    let cache_key = crate::neuro_agent_setup_cache::decode_key(request, batch, salt);
    if let Some(hit) = crate::neuro_agent_setup_cache::take_decoded(cache_key) {
        return hit;
    }
    let header = header_of(request.signature, request.language);
    let prompt_text = format!("{header} ");
    let prefix_text = crate::neuro_agent_prompt::prefix_text(request);
    let enc_start = std::time::Instant::now();
    let prefix_tokens: Vec<u32> =
        crate::neuro_agent_setup_cache::prefix_tokens(&prefix_text, tokenizer, MAX_ATTENTION_STEPS);
    let enc_ms = enc_start.elapsed().as_millis();
    let seed_start = std::time::Instant::now();
    let contract = merge_language(parse_contract(request.signature), request.language);
    let events_key = format!(
        "{prompt_text}\u{1}{}\u{1}{}\u{1}{}",
        request.task, request.feedback, request.vault_context
    );
    let events =
        crate::neuro_agent_setup_cache::cached_events(&events_key, MAX_ATTENTION_STEPS, || {
            prompt_events(tokenizer, request, &prompt_text)
        });
    let (backend, state) = attention_seed(attention, &events, batch);
    let seed_ms = seed_start.elapsed().as_millis();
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
    trace_decode_setup(&prefix_tokens, enc_ms, seed_ms, engine_ms, prefix_ms);
    if let (Some(gpu), Some(base)) = (token_logits, prefix_logits.as_deref())
        && batch >= 8
    {
        let input = batch::BatchInput {
            gpu,
            attention_state: &state,
            brain,
            tokenizer,
            request,
            header: &header,
            prompt_text: &prompt_text,
            prefix_tokens: &prefix_tokens,
            contract: &contract,
            batch,
            salt,
            base_logits: base,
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
            let seed = lane_seed(index, salt, header_hash, task_hash);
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
                    temperature_milli: lane_temperature(index),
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
pub fn decode_single(
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
    request: &DecodeRequest<'_>,
    seed: u32,
) -> String {
    decode_batch(
        None,
        brain,
        tokenizer,
        request,
        2,
        u32_to_usize(seed) % 1_000_000,
    )
    .1
    .into_iter()
    .nth(1)
    .unwrap_or_default()
}
