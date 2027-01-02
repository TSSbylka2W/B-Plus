use super::step::choose_with_logits;
use super::{
    Beam, DecodeContext, DecodeRequest, Phase, decode_max_tokens, gpu_token_logits_for, header_of,
};
use crate::brain_model::BrainModel;
use crate::brain_model_slice::CONTEXT_TOKEN_LIMIT;
use crate::code_tokenizer::CodeTokenizer;
use crate::compiler_axes::{CompilerAxes, hash_text};
use crate::decoder_guard::{Contract, merge_language, parse_contract};
use crate::gpu_token_logits::GpuTokenLogits;
use crate::neuro_agent_snn_events::{attention_seed, prompt_events};
use crate::spiking_attention::{AttentionState, SpikingAttention};
use crate::usize_to_u32;
use crate::verify_pool_types::CodeLanguage;
use rayon::prelude::*;

pub struct MultiItem<'a> {
    pub request: &'a DecodeRequest<'a>,
    pub batch: usize,
    pub salt: usize,
    pub scale: i64,
}

struct Group<'a> {
    request: &'a DecodeRequest<'a>,
    header: String,
    prompt_text: String,
    prefix_tokens: Vec<u32>,
    contract: Contract,
    language: CodeLanguage,
    state: AttentionState,
    backend: String,
    base: Vec<i64>,
    batch: usize,
    salt: usize,
    scale: i64,
}

fn build_group<'a>(
    attention: Option<&SpikingAttention>,
    tokenizer: &CodeTokenizer,
    gpu: &GpuTokenLogits,
    item: &MultiItem<'a>,
) -> Option<Group<'a>> {
    let batch = item
        .batch
        .clamp(1, crate::spiking_attention::MAX_ATTN_BATCH);
    if batch < 8 {
        return None;
    }
    let request = item.request;
    let header = header_of(request.signature, request.language);
    let prompt_text = format!("{header} ");
    let prefix_text = crate::neuro_agent_prompt::prefix_text(request);
    let prefix_tokens =
        crate::neuro_agent_setup_cache::prefix_tokens(&prefix_text, tokenizer, CONTEXT_TOKEN_LIMIT);
    let contract = merge_language(parse_contract(request.signature), request.language);
    let events_key = format!(
        "{prompt_text}\u{1}{}\u{1}{}\u{1}{}",
        request.task, request.feedback, request.vault_context
    );
    let events = crate::neuro_agent_setup_cache::cached_events(
        &events_key,
        super::MAX_ATTENTION_STEPS,
        || prompt_events(tokenizer, request, &prompt_text),
    );
    let (backend, state) = attention_seed(attention, &events, batch);
    let base = gpu.logits(&prefix_tokens).ok()?;
    Some(Group {
        request,
        header,
        prompt_text,
        prefix_tokens,
        contract,
        language: request.language,
        state,
        backend,
        base,
        batch,
        salt: item.salt,
        scale: item.scale,
    })
}

fn beam_meta(groups: &[Option<Group<'_>>]) -> (Vec<Beam>, Vec<(usize, usize, u32)>) {
    let mut beams = Vec::new();
    let mut meta = Vec::new();
    for (group_index, slot) in groups.iter().enumerate() {
        let Some(group) = slot.as_ref() else {
            continue;
        };
        let header_hash = hash_text(&group.header);
        let task_hash = hash_text(group.request.task);
        for index in 0..group.batch {
            let seed = super::batch::seed_of(index, group.salt, header_hash, task_hash);
            let mut beam = Beam::new(
                group.prefix_tokens.clone(),
                group.prompt_text.clone(),
                &group.contract,
                group.state.row(index),
            );
            beam.axes = CompilerAxes::from_signature(&group.prompt_text, group.request.task);
            beam.logits = Some(group.base.clone());
            beam.cached_tokens = group.prefix_tokens.len();
            beams.push(beam);
            meta.push((group_index, index, seed));
        }
    }
    (beams, meta)
}

fn choose_step(
    groups: &[Option<Group<'_>>],
    beams: &mut [Beam],
    meta: &[(usize, usize, u32)],
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
    step: usize,
) -> Vec<bool> {
    beams
        .par_iter_mut()
        .zip(meta.par_iter())
        .map(|(beam, &(group_index, local, seed))| {
            if beam.phase == Phase::Done {
                return false;
            }
            let Some(Some(group)) = groups.get(group_index) else {
                return false;
            };
            let context = DecodeContext {
                brain,
                tokenizer,
                state: &group.state,
                contract: &group.contract,
                language: group.language,
                prompt_text: &group.prompt_text,
                prefix_tokens: &group.prefix_tokens,
                task_text: group.request.task,
                batch_index: local,
                seed,
                temperature_milli: super::batch::lane_temperature_scaled(
                    local,
                    group.batch,
                    group.scale,
                ),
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

fn run_gpu_loop(
    groups: &[Option<Group<'_>>],
    beams: &mut [Beam],
    meta: &[(usize, usize, u32)],
    gpu: &GpuTokenLogits,
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
) -> Option<()> {
    if beams.is_empty() {
        return Some(());
    }
    let neurons = usize_to_u32(brain.shape.neurons);
    let vocab = tokenizer.len();
    let max_tokens = decode_max_tokens();
    for step in 0..max_tokens {
        let advanced = choose_step(groups, beams, meta, brain, tokenizer, step);
        if !advanced.iter().any(|&flag| flag) {
            break;
        }
        let (rows, ops) = super::batch::collect_rows(beams, &advanced, neurons);
        if ops.is_empty() {
            continue;
        }
        let computed = gpu.rows_batch_flat(&rows).ok()?;
        if !super::batch::apply_rows(beams, &advanced, &ops, &computed, vocab) {
            return None;
        }
    }
    Some(())
}

pub fn decode_many(
    attention: Option<&SpikingAttention>,
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
    items: &[MultiItem<'_>],
) -> Vec<(String, Vec<String>)> {
    let gpu_logits = if attention.is_some() {
        gpu_token_logits_for(brain, tokenizer)
    } else {
        None
    };
    if items.is_empty() {
        return Vec::new();
    }
    let groups: Vec<Option<Group<'_>>> = items
        .iter()
        .map(|item| {
            gpu_logits
                .as_deref()
                .and_then(|gpu| build_group(attention, tokenizer, gpu, item))
        })
        .collect();
    let (mut beams, meta) = beam_meta(&groups);
    let gpu_ok = gpu_logits.as_deref().is_some_and(|gpu| {
        run_gpu_loop(&groups, &mut beams, &meta, gpu, brain, tokenizer).is_some()
    });
    if !gpu_ok {
        return items
            .iter()
            .map(|item| decode_item(item, attention, brain, tokenizer))
            .collect();
    }
    let mut outputs: Vec<(String, Vec<String>)> = groups
        .iter()
        .map(|slot| {
            slot.as_ref().map_or((String::new(), Vec::new()), |group| {
                (group.backend.clone(), Vec::new())
            })
        })
        .collect();
    for (beam, &(group_index, _, _)) in beams.iter().zip(meta.iter()) {
        let Some(Some(group)) = groups.get(group_index) else {
            continue;
        };
        if let Some((_, list)) = outputs.get_mut(group_index) {
            list.push(super::batch::finish_text(beam, group.language));
        }
    }
    for (index, slot) in groups.iter().enumerate() {
        if slot.is_none() {
            let item = &items[index];
            if let Some(out) = outputs.get_mut(index) {
                *out = decode_item(item, attention, brain, tokenizer);
            }
        }
    }
    outputs
}

fn decode_item(
    item: &MultiItem<'_>,
    attention: Option<&SpikingAttention>,
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
) -> (String, Vec<String>) {
    crate::neuro_agent_snn::set_exploration_scale(item.scale);
    super::decode_batch(
        attention,
        brain,
        tokenizer,
        item.request,
        item.batch,
        item.salt,
    )
}
