use crate::verify_pool_types::VerifyRequest as Request;
pub use crate::verify_pool_types::{
    CodeLanguage, REWARD_FLOOR_MILLI, REWARD_STYLE_MILLI, REWARD_SUCCESS_MILLI,
    REWARD_SYNTAX_MILLI, Reward, VerifyDiagnostic, VerifyRequest, diagnostic_item,
};
use crate::verify_rust::check_rust_syntax;
pub use crate::verify_rust_cargo::cargo_check_calls;
use crate::verify_rust_cargo::{cargo_check, cargo_clippy};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const DEFAULT_WORKERS: usize = 44;

pub fn default_workers() -> usize {
    std::thread::available_parallelism()
        .map_or(4, std::num::NonZeroUsize::get)
        .clamp(1, DEFAULT_WORKERS)
}

pub fn verify_one(request: &Request) -> Reward {
    let reward = match request.language {
        CodeLanguage::BPlus => Reward::from_diagnostics(crate::verify_bplus::verify_bplus(
            &request.file,
            &request.source,
        )),
        CodeLanguage::Rust => {
            let syntax = check_rust_syntax(&request.source);
            if syntax.is_empty() {
                Reward::passed()
            } else {
                Reward::from_diagnostics(syntax)
            }
        }
    };
    reward.with_dense(&request.source, request.language)
}

pub fn verify_batch(requests: &[Request], workers: usize) -> Vec<Reward> {
    if requests.is_empty() {
        return Vec::new();
    }
    let worker_count = workers.clamp(1, requests.len().min(DEFAULT_WORKERS));
    let next = Arc::new(AtomicUsize::new(0));
    let (sender, receiver) = std::sync::mpsc::channel::<(usize, Reward)>();
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            let next = Arc::clone(&next);
            let sender = sender.clone();
            scope.spawn(move || {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(request) = requests.get(index) else {
                        break;
                    };
                    let reward = verify_one(request);
                    if sender.send((index, reward)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut results = vec![Reward::default(); requests.len()];
        for (index, reward) in receiver {
            if let Some(slot) = results.get_mut(index) {
                *slot = reward;
            }
        }
        results
    })
}

pub fn verify_final_cargo(source: &str, flags: &[&str]) -> Vec<VerifyDiagnostic> {
    match cargo_check(source, flags) {
        Ok(items) => items,
        Err(message) => {
            let len = u32::try_from(source.len()).unwrap_or(u32::MAX);
            vec![diagnostic_item("E-CARGO", &message, 0, len, true)]
        }
    }
}

pub fn verify_final_clippy(source: &str) -> Vec<VerifyDiagnostic> {
    match cargo_clippy(source) {
        Ok(items) => items,
        Err(message) => {
            let len = u32::try_from(source.len()).unwrap_or(u32::MAX);
            vec![diagnostic_item("E-CARGO", &message, 0, len, true)]
        }
    }
}

pub fn boundary_equivalence(before: &str, after: &str) -> bool {
    crate::neuro_agent_opt_laws::boundary_equivalence(before, after)
}

pub fn math_examiner(reward: Reward, baseline: Option<&str>, candidate: &str) -> Reward {
    crate::neuro_agent_opt::efficiency_reward(reward, true, baseline, candidate)
}

pub fn best_index(rewards: &[Reward]) -> Option<usize> {
    rewards
        .iter()
        .enumerate()
        .filter(|(_, reward)| reward.passed)
        .max_by_key(|(index, reward)| (reward.value_milli, std::cmp::Reverse(*index)))
        .map(|(index, _)| index)
        .or_else(|| {
            rewards
                .iter()
                .enumerate()
                .max_by_key(|(index, reward)| {
                    (
                        reward.value_milli,
                        std::cmp::Reverse(reward.diagnostics.len()),
                        std::cmp::Reverse(*index),
                    )
                })
                .map(|(index, _)| index)
        })
}

pub fn worst_ranked(rewards: &[Reward], limit: usize) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..rewards.len()).collect();
    indices.sort_by_key(|index| {
        let reward = rewards.get(*index).cloned().unwrap_or_default();
        (
            std::cmp::Reverse(reward.value_milli),
            reward.syntax_errors,
            reward.style_errors,
            *index,
        )
    });
    indices.truncate(limit);
    indices
}

pub fn token_spans(
    tokenizer: &crate::code_tokenizer::CodeTokenizer,
    source: &str,
) -> Vec<(u32, u32)> {
    let ids = tokenizer.encode(source);
    let bytes = source.as_bytes();
    let mut spans = Vec::with_capacity(ids.len());
    let mut cursor = 0_usize;
    for id in ids {
        let piece = tokenizer.decode(&[id]);
        if piece.is_empty() {
            continue;
        }
        let found = source
            .get(cursor..)
            .and_then(|tail| tail.find(&piece))
            .map(|offset| cursor.saturating_add(offset));
        let start = found.unwrap_or(cursor).min(bytes.len());
        let end = start.saturating_add(piece.len()).min(bytes.len());
        spans.push((
            u32::try_from(start).unwrap_or(u32::MAX),
            u32::try_from(end).unwrap_or(u32::MAX),
        ));
        cursor = end;
    }
    spans
}

pub fn dense_reward_vectors(
    tokenizer: &crate::code_tokenizer::CodeTokenizer,
    source: &str,
    reward: &Reward,
) -> (Vec<u32>, Vec<i32>) {
    let tokens = tokenizer.encode(source);
    let spans = token_spans(tokenizer, source);
    let rewards = reward.dense_span_rewards(&spans);
    (tokens, rewards)
}

#[cfg(test)]
#[path = "verify_pool_tests.rs"]
mod tests;
