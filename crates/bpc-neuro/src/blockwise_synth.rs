#[path = "blockwise_blocks.rs"]
mod blocks;
#[path = "blockwise_compile.rs"]
mod compile;

use blocks::{BLOCKWISE_MAX_BLOCKS, choose_block, prompt_for, wrap};
use compile::{check_source, elapsed_ms};
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource, flag_value};
use crate::neuro_agent_prepare::GenerationRequest;
use crate::neuro_agent_snn::{DecodeRequest, decode_batch};
use crate::verify_pool_types::CodeLanguage;

pub const BLOCKWISE_ATTEMPTS: usize = 2;

fn env_override() -> Option<bool> {
    std::env::var("BPC_BLOCKWISE")
        .ok()
        .map(|value| flag_value(&value))
}

pub fn triggered(
    task: &AgentTask,
    iteration: usize,
    task_text: &str,
    long_candidate: bool,
) -> bool {
    if task.language != CodeLanguage::Rust {
        return false;
    }
    if let Some(flag) = env_override() {
        return flag;
    }
    if iteration == 0 && long_candidate {
        return true;
    }
    crate::neuro_agent_signature::has_complex_contract(&task.signature)
        || task_text.len() > 120
        || task.signature.lines().count() > 1
}

fn decode_block(
    generation: &GenerationRequest<'_>,
    prompt_task: &str,
    feedback: &str,
    salt: usize,
) -> Option<String> {
    let request = DecodeRequest {
        language: CodeLanguage::Rust,
        signature: &generation.task.signature,
        task: prompt_task,
        feedback,
        vault_context: generation.vault,
    };
    let (_, decoded) = decode_batch(
        generation.attention,
        generation.brain,
        generation.tokenizer,
        &request,
        1,
        salt,
    );
    decoded.into_iter().find(|item| !item.trim().is_empty())
}

fn attempt_block(
    generation: &GenerationRequest<'_>,
    feedback_text: &str,
    index: usize,
    verified: &[String],
    last_error: &str,
) -> Option<(Vec<String>, bool, String, usize)> {
    let task = generation.task;
    let task_text = task.task.as_deref().unwrap_or("");
    let mut error = last_error.to_owned();
    for attempt in 0..BLOCKWISE_ATTEMPTS {
        let prompt = prompt_for(task_text, index, verified, &error);
        let attempt_feedback = if verified.is_empty() {
            feedback_text.to_owned()
        } else {
            format!(
                "{feedback_text}\nVerified prefix:\n{}\n{error}",
                verified.join("\n")
            )
        };
        let salt = usize::try_from(task.seed).unwrap_or(0).wrapping_add(
            index
                .saturating_mul(17)
                .wrapping_add(attempt.saturating_mul(101)),
        );
        let Some(decoded) = decode_block(generation, &prompt, &attempt_feedback, salt) else {
            "empty neural block".clone_into(&mut error);
            continue;
        };
        let previous = verified.last().map(String::as_str);
        let Some(block) = choose_block(&decoded, index, previous) else {
            "no block found in neural output".clone_into(&mut error);
            continue;
        };
        let mut next = verified.to_vec();
        next.push(block);
        let probe = wrap(task, &next, true);
        let (ok, diagnostics) = check_source(&probe);
        if ok {
            let full = wrap(task, &next, false);
            let (full_ok, full_diag) = check_source(&full);
            return Some((next, full_ok, full_diag, 2));
        }
        error = diagnostics;
    }
    None
}

pub fn synthesize(
    generation: &GenerationRequest<'_>,
    feedback_text: &str,
) -> Option<(TaggedSource, usize, usize)> {
    let task = generation.task;
    let mut verified: Vec<String> = Vec::new();
    let mut last_error = String::new();
    let mut checks = 0_usize;
    for index in 0..BLOCKWISE_MAX_BLOCKS {
        let (next, full_ok, full_diag, used) =
            attempt_block(generation, feedback_text, index, &verified, &last_error)?;
        checks = checks.saturating_add(used);
        verified = next;
        if full_ok {
            let full = wrap(task, &verified, false);
            return Some((
                TaggedSource::new(full, SourceOrigin::Nn),
                verified.len(),
                checks,
            ));
        }
        last_error = full_diag;
    }
    if verified.is_empty() {
        return None;
    }
    let full = wrap(task, &verified, false);
    let (ok, _) = check_source(&full);
    if ok {
        return Some((
            TaggedSource::new(full, SourceOrigin::Nn),
            verified.len(),
            checks.saturating_add(1),
        ));
    }
    None
}

pub fn maybe_add_blockwise(
    sources: &mut Vec<TaggedSource>,
    generation: &GenerationRequest<'_>,
    feedback_text: &str,
    iteration: usize,
    meta: &mut crate::neuro_agent::AgentMeta,
) {
    let task_text = generation.task.task.as_deref().unwrap_or("");
    let long_candidate = sources
        .iter()
        .any(|item| item.source.lines().count() >= 12);
    if !triggered(generation.task, iteration, task_text, long_candidate) {
        return;
    }
    let start = std::time::Instant::now();
    let result = synthesize(generation, feedback_text);
    let elapsed = elapsed_ms(start);
    match result {
        Some((item, blocks, checks)) => {
            if !sources
                .iter()
                .any(|existing| existing.source == item.source)
            {
                sources.push(item);
            }
            meta.trace.push(format!(
                "BlockwiseSynth blocks={blocks} checks={checks} ms={elapsed} status=compiled"
            ));
        }
        None => {
            meta.trace.push(format!(
                "BlockwiseSynth blocks=0 checks=0 ms={elapsed} status=incomplete"
            ));
        }
    }
}

#[cfg(test)]
#[path = "blockwise_tests.rs"]
mod tests;
