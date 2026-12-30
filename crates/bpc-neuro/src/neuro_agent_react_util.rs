use crate::neuro_agent::{AgentMeta, AgentOutcome, AgentTask, TOP_FEEDBACK};
use crate::neuro_agent_finish::{FailureDraft, failure_outcome};
use crate::neuro_agent_gen::diagnostic_text;
use crate::verify_pool::{verify_final_clippy, worst_ranked};
use crate::verify_pool_types::{CodeLanguage, Reward, VerifyDiagnostic};

pub fn one_line(text: &str, limit: usize) -> String {
    let collapsed: String = text.split_whitespace().collect::<Vec<&str>>().join(" ");
    collapsed.chars().take(limit).collect()
}

pub fn dedup_sources(sources: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for source in sources {
        if !out.iter().any(|seen| seen == &source) {
            out.push(source);
        }
    }
    out
}

fn feedback_from(
    rewards: &[Reward],
    sources: &[String],
    limit: usize,
) -> (Vec<VerifyDiagnostic>, String) {
    let mut diagnostics = Vec::new();
    let mut text = String::new();
    for index in worst_ranked(rewards, limit) {
        let Some(reward) = rewards.get(index) else {
            continue;
        };
        let source = sources.get(index).map_or("", String::as_str);
        text.push_str(&diagnostic_text(&reward.diagnostics, source));
        for item in &reward.diagnostics {
            if diagnostics.len() < 32 {
                diagnostics.push(item.clone());
            }
        }
    }
    (diagnostics, text)
}

pub fn next_feedback(
    checked: &[Reward],
    sources: &[String],
) -> (Vec<VerifyDiagnostic>, String, String) {
    let (diagnostics, text) = feedback_from(checked, sources, TOP_FEEDBACK);
    let first = diagnostics.first().map_or_else(
        || "no-diagnostics".to_owned(),
        |item| format!("{}:{}", item.code, item.message),
    );
    (diagnostics, text, first)
}

pub fn trace_repairs(
    meta: &mut AgentMeta,
    iteration: usize,
    repaired_before: usize,
    repaired_inline: bool,
) {
    if repaired_before > 0_usize {
        meta.trace.push(format!(
            "Fix iteration={} applied previous diagnostics to {} candidate(s)",
            iteration.saturating_add(1),
            repaired_before
        ));
    }
    if repaired_inline {
        meta.trace.push(format!(
            "Fix iteration={} repaired problematic line(s) and re-verified",
            iteration.saturating_add(1)
        ));
    }
}

pub fn cargo_failure(
    task: &AgentTask,
    iteration: usize,
    source: &str,
    backend: &str,
    updates: usize,
    meta: &mut AgentMeta,
) -> Option<AgentOutcome> {
    if !task.cargo_check || task.language != CodeLanguage::Rust {
        return None;
    }
    let items = verify_final_clippy(source);
    if items.is_empty() {
        return None;
    }
    let reward = Reward::from_diagnostics(items.clone());
    let diagnostics = diagnostic_text(&items, source);
    meta.trace.push(format!(
        "Fix iteration={} cargo-clippy diagnostic={}",
        iteration.saturating_add(1),
        one_line(&diagnostics, 240)
    ));
    Some(failure_outcome(
        task,
        FailureDraft {
            iterations: iteration.saturating_add(1),
            reward_milli: reward.value_milli,
            diagnostics,
            code: source.to_owned(),
            backend: backend.to_owned(),
            stdp_updates: updates,
        },
        meta,
    ))
}
