use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::compiler_axes::{AXIS_CONTRACT, AXIS_VAULT, CompilerAxes, hash_text};
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_bplus;
use crate::neuro_agent_codegen_common::header_line;
use crate::neuro_agent_codegen_rust;
use crate::neuro_agent_plan::TaskPlan;
use crate::neuro_agent_semantic::semantic_check;
use crate::neuro_agent_snn::{DecodeRequest, decode_batch};
use crate::spiking_attention::{
    AttentionConfig, AttentionState, KV_DIM, SpikingAttention, hash_word, pack_event,
};
use crate::spiking_attention_cpu::run_cpu_reference;
use crate::usize_to_u32;
use crate::verify_pool_types::CodeLanguage;

pub struct CodeGenRequest<'a> {
    pub task: &'a AgentTask,
    pub plan: &'a TaskPlan,
    pub vault: &'a str,
    pub feedback: &'a str,
    pub brain: &'a BrainModel,
    pub tokenizer: &'a CodeTokenizer,
    pub attention: Option<&'a SpikingAttention>,
    pub batch: usize,
    pub salt: usize,
    pub micro: bool,
}

fn prompt_text(request: &CodeGenRequest<'_>) -> String {
    format!(
        "{} {} {}",
        header_line(request.task),
        request.task.task.as_deref().unwrap_or(""),
        request.feedback
    )
}

fn event_tokens(tokenizer: &CodeTokenizer, request: &CodeGenRequest<'_>) -> Vec<u32> {
    let mut events = Vec::new();
    for token in tokenizer.encode(&prompt_text(request)) {
        if events.len() >= 512 {
            break;
        }
        events.push(pack_event(AXIS_CONTRACT, token));
    }
    for token in tokenizer.encode(request.vault) {
        if events.len() >= 512 {
            break;
        }
        events.push(pack_event(AXIS_VAULT, token));
    }
    events
}

fn attention_seed(
    request: &CodeGenRequest<'_>,
    batch: usize,
) -> (String, AttentionState) {
    let events = event_tokens(request.tokenizer, request);
    if events.is_empty() {
        return (
            "cpu-reference".to_owned(),
            AttentionState::zero(batch, KV_DIM),
        );
    }
    let Ok(config) = AttentionConfig::new(batch, events.len(), KV_DIM) else {
        return (
            "cpu-reference".to_owned(),
            AttentionState::zero(batch, KV_DIM),
        );
    };
    let repeated: Vec<u32> = (0..batch).flat_map(|_| events.iter().copied()).collect();
    if let Some(attention) = request.attention
        && let Ok(state) = attention.run(&config, &repeated)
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

fn snn_score(brain: &BrainModel, tokenizer: &CodeTokenizer, source: &str) -> i64 {
    let tokens = tokenizer.encode(source);
    let mut score = 0_i64;
    for (index, &token) in tokens.iter().enumerate() {
        let context = tokens.get(..index).unwrap_or(&[]);
        let local = i64::from(brain.transition_score(context, token));
        score = score.saturating_add(local.saturating_mul(4));
    }
    score
}

fn attention_score(
    state: &AttentionState,
    row: usize,
    tokenizer: &CodeTokenizer,
    axes: &CompilerAxes,
    source: &str,
) -> i64 {
    if state.batch == 0 {
        return 0;
    }
    let index_row = row % state.batch;
    let tokens = tokenizer.encode(source);
    let mut score = 0_i64;
    for &token in &tokens {
        let readout = i64::from(state.readout(index_row, AXIS_CONTRACT, token)) / 128;
        let axis_bits = i64::from(axes.axis_readout(AXIS_CONTRACT, token) & 63);
        score = score.saturating_add(readout).saturating_add(axis_bits);
    }
    score
}

fn push_candidate(out: &mut Vec<String>, source: &str, optimize: bool) {
    if source.trim().is_empty() {
        return;
    }
    if !out.iter().any(|item| item == source) {
        out.push(source.to_owned());
    }
    if optimize {
        let (optimized, _) = crate::neuro_agent_opt::optimize_source(source);
        if optimized != source && !out.iter().any(|item| item == &optimized) {
            out.push(optimized);
        }
    }
}

fn collect_candidates(request: &CodeGenRequest<'_>, width: usize) -> Vec<String> {
    let task = request.task;
    let plan = request.plan;
    let mut out = Vec::new();
    if let Some(seed) = task.seed_source.as_deref()
        && !seed.trim().is_empty()
    {
        push_candidate(&mut out, seed, task.optimize || plan.optimize);
        return out;
    }
    for source in crate::typed_synth::candidates(task, request.vault) {
        push_candidate(&mut out, &source, task.optimize || plan.optimize);
    }
    for source in crate::neuro_agent_ir_codegen::ir_candidates(task, plan) {
        push_candidate(&mut out, &source, task.optimize || plan.optimize);
    }
    let templates = match plan.language {
        CodeLanguage::BPlus => neuro_agent_codegen_bplus::candidates(task, plan),
        CodeLanguage::Rust => neuro_agent_codegen_rust::candidates(task, plan),
    };
    for source in templates {
        push_candidate(&mut out, &source, task.optimize || plan.optimize);
    }
    let decode = DecodeRequest {
        language: task.language,
        signature: &task.signature,
        task: task.task.as_deref().unwrap_or(""),
        feedback: request.feedback,
        vault_context: request.vault,
    };
    let (_, decoded) = decode_batch(
        request.attention,
        request.brain,
        request.tokenizer,
        &decode,
        width,
        request.salt,
    );
    for source in decoded {
        push_candidate(&mut out, &source, task.optimize || plan.optimize);
    }
    out
}

fn feedback_bonus(plan: &TaskPlan, feedback: &str, source: &str) -> i64 {
    if feedback.trim().is_empty() {
        return 0;
    }
    let mut bonus = 0_i64;
    for (name, _) in &plan.params {
        if feedback.contains(name.as_str()) && source.matches(name.as_str()).count() > 1 {
            bonus = bonus.saturating_add(20_000);
        }
    }
    if feedback.contains("conditional task requires comparison") && source.contains('>') {
        bonus = bonus.saturating_add(10_000);
    }
    bonus
}

fn rank_candidates(
    request: &CodeGenRequest<'_>,
    state: &AttentionState,
    axes: &CompilerAxes,
    candidates: Vec<String>,
) -> Vec<String> {
    let mut scored: Vec<(i64, usize, String)> = candidates
        .into_iter()
        .enumerate()
        .map(|(index, source)| {
            let semantic_bonus = if semantic_check(request.plan, &source).is_empty() {
                1_000_000_i64
            } else {
                0_i64
            };
            let ir_bonus = if request.plan.ir.explicit_rules > 0
                && crate::neuro_agent_ir_codegen::ir_candidates(request.task, request.plan)
                    .first()
                    .is_some_and(|primary| primary == &source)
            {
                1_000_000_000_000_000_i64
            } else {
                0_i64
            };
            let brain = snn_score(request.brain, request.tokenizer, &source);
            let attention =
                attention_score(state, index, request.tokenizer, axes, &source);
            let seed = hash_text(&request.task.signature)
                .wrapping_add(usize_to_u32(request.salt))
                .wrapping_add(usize_to_u32(index));
            let noise = i64::from(hash_word(seed) & 15);
            let feedback = feedback_bonus(request.plan, request.feedback, &source);
            (
                semantic_bonus
                    .saturating_add(ir_bonus)
                    .saturating_add(brain)
                    .saturating_add(attention)
                    .saturating_add(feedback)
                    .saturating_add(noise),
                index,
                source,
            )
        })
        .collect();
    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.cmp(&right.1))
    });
    scored.into_iter().map(|(_, _, source)| source).collect()
}

pub fn generate_sources(request: &CodeGenRequest<'_>) -> (String, Vec<String>) {
    let gpu = crate::batch_width::gpu_ready(
        request.attention.is_some(),
        request.brain.shape.layers,
        request.brain.shape.neurons,
        request.tokenizer.len(),
    );
    let width = if request.micro {
        crate::batch_width::micro_width(gpu)
    } else {
        crate::batch_width::width(request.batch, gpu)
    };
    let typed = crate::typed_synth::candidates(request.task, request.vault);
    let candidates = collect_candidates(request, width);
    let candidate_count = candidates.len().max(1);
    let (backend, state) = attention_seed(request, candidate_count);
    let axes = CompilerAxes::from_signature(
        &request.task.signature,
        request.task.task.as_deref().unwrap_or(""),
    );
    let ranked = rank_candidates(request, &state, &axes, candidates);
    let mut ordered: Vec<String> = Vec::new();
    for source in &typed {
        if ranked.iter().any(|item| item == source) && !ordered.contains(source) {
            ordered.push(source.clone());
        }
    }
    for source in ranked {
        if !ordered.contains(&source) {
            ordered.push(source);
        }
    }
    let ranked = ordered;
    let count = width;
    let mut sources = Vec::with_capacity(count);
    if ranked.is_empty() {
        sources.push(format!("{}\n", header_line(request.task)));
        return (backend, sources);
    }
    for index in 0..count {
        if let Some(source) = ranked.get(index % ranked.len()) {
            sources.push(source.clone());
        }
    }
    (backend, sources)
}
