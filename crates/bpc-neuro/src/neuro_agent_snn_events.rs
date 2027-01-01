use crate::code_tokenizer::CodeTokenizer;
use crate::compiler_axes::{
    AXIS_CONTRACT, AXIS_EXPECTED_TYPE, AXIS_INTERVAL, AXIS_OWNERSHIP, AXIS_STRICT_RULES,
    AXIS_SYNTAX_DEPTH, AXIS_VAULT,
};
use crate::neuro_agent_snn::{DecodeRequest, MAX_ATTENTION_STEPS};
use crate::spiking_attention::{
    AttentionConfig, AttentionState, KV_DIM, SpikingAttention, pack_event,
};
use crate::spiking_attention_cpu::run_cpu_reference;

pub fn axis_of(piece: &str) -> usize {
    let trimmed = piece.trim();
    if matches!(
        trimmed,
        "i8" | "i16"
            | "i32"
            | "i64"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "f32"
            | "f64"
            | "bool"
            | "string"
            | "Global"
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

pub fn prompt_events(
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

pub fn attention_seed(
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
        |_| {
            (
                "cpu-reference".to_owned(),
                AttentionState::zero(batch, KV_DIM),
            )
        },
        |state| ("cpu-reference".to_owned(), state),
    )
}
