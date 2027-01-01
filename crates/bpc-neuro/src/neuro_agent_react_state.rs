use crate::Result;
use crate::neuro_agent::{AgentMeta, AgentOutcome, AgentTask};
use crate::neuro_agent_finish::{FailureDraft, SuccessInput, complete_success};
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource};
use crate::neuro_agent_react_util::{cargo_failure, next_feedback, one_line};
use crate::verify_pool_types::{Reward, VerifyDiagnostic};
use std::path::Path;
use std::time::Instant;

pub fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

pub struct ReactBuffers {
    pub feedback_text: String,
    pub feedback: Vec<VerifyDiagnostic>,
    pub last_code: String,
    pub last_diag: String,
    pub last_diag_sig: String,
    pub last_reward: i32,
    pub last_backend: String,
    pub last_updates: usize,
    pub last_origin: SourceOrigin,
    pub executed: usize,
}

impl Default for ReactBuffers {
    fn default() -> Self {
        Self {
            feedback_text: String::new(),
            feedback: Vec::new(),
            last_code: String::new(),
            last_diag: String::new(),
            last_diag_sig: String::new(),
            last_reward: -4000,
            last_backend: String::from("cpu-reference"),
            last_updates: 0,
            last_origin: SourceOrigin::Ir,
            executed: 0,
        }
    }
}

fn diagnostics_signature(diagnostics: &[VerifyDiagnostic]) -> String {
    diagnostics
        .iter()
        .take(2)
        .map(|item| item.code.clone())
        .collect::<Vec<String>>()
        .join(" | ")
}

fn record_failure(
    best_source: &str,
    text: &str,
    fallback: &str,
    diagnostics: Vec<VerifyDiagnostic>,
    buffers: &mut ReactBuffers,
) -> bool {
    let chosen = if text.trim().is_empty() {
        fallback
    } else {
        text
    };
    let signature = diagnostics_signature(&diagnostics);
    let same_signature = !signature.is_empty() && buffers.last_diag_sig == signature;
    let repeated =
        same_signature || (buffers.last_code == best_source && buffers.last_diag == chosen);
    buffers.feedback = diagnostics;
    buffers.feedback_text = crate::neuro_agent_refine::feedback_context(chosen, best_source);
    best_source.clone_into(&mut buffers.last_code);
    chosen.clone_into(&mut buffers.last_diag);
    buffers.last_diag_sig = signature;
    repeated
}

pub fn finish_success(
    root: &Path,
    task: &AgentTask,
    meta: &mut AgentMeta,
    started: Instant,
    iteration: usize,
    best_source: &str,
    buffers: &ReactBuffers,
) -> Result<AgentOutcome> {
    meta.elapsed_ms = elapsed_ms(started);
    let cargo = cargo_failure(
        task,
        iteration,
        best_source,
        &buffers.last_backend,
        buffers.last_updates,
        meta,
    );
    if let Some(outcome) = cargo {
        return Ok(outcome);
    }
    let input = SuccessInput {
        iteration,
        source: best_source,
        backend: buffers.last_backend.clone(),
        updates: buffers.last_updates,
        reward_milli: buffers.last_reward,
    };
    complete_success(root, task, meta, input)
}

pub fn note_iteration_failure(
    sources: &[TaggedSource],
    checked: &[Reward],
    iteration: usize,
    best_source: &str,
    meta: &mut AgentMeta,
    buffers: &mut ReactBuffers,
) -> bool {
    let source_texts: Vec<String> = sources.iter().map(|item| item.source.clone()).collect();
    let (diagnostics, text, first_diag) = next_feedback(checked, &source_texts);
    meta.trace.push(format!(
        "Fix iteration={} feedback={}",
        iteration.saturating_add(1),
        one_line(&first_diag, 240)
    ));
    record_failure(best_source, &text, &first_diag, diagnostics, buffers)
}

pub fn failure_draft(buffers: ReactBuffers) -> FailureDraft {
    FailureDraft {
        iterations: buffers.executed,
        reward_milli: buffers.last_reward,
        diagnostics: buffers.last_diag,
        code: buffers.last_code,
        backend: buffers.last_backend,
        stdp_updates: buffers.last_updates,
    }
}
