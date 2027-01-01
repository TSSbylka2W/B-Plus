use crate::cegis_bplus::{best_index, pick_next};
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_cegis::pbe_candidates;
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource};
use crate::verify_pool_types::{CodeLanguage, Reward, VerifyDiagnostic};

const WORKERS: usize = 8;

fn feedback_text(diagnostics: &[VerifyDiagnostic]) -> String {
    diagnostics
        .iter()
        .map(|item| item.message.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn pbe_sources(task: &AgentTask, diagnostics: &[VerifyDiagnostic]) -> Vec<String> {
    let text = feedback_text(diagnostics);
    if !text.contains("bpc_call=") {
        return Vec::new();
    }
    pbe_candidates(task, &text, &[])
}

pub fn augment(task: &AgentTask, sources: &mut Vec<TaggedSource>, checked: &mut Vec<Reward>) -> usize {
    if task.language != CodeLanguage::Rust
        || sources.is_empty()
        || sources.len() != checked.len()
    {
        return 0;
    }
    let Some(best) = best_index(checked) else {
        return 0;
    };
    let Some(seed_reward) = checked.get(best).cloned() else {
        return 0;
    };
    if seed_reward.passed {
        return 0;
    }
    let current = sources
        .get(best)
        .map_or_else(String::new, |item| item.source.clone());
    let candidates = pbe_sources(task, &seed_reward.diagnostics);
    if candidates.is_empty() {
        return 0;
    }
    let verdicts = crate::iron_oracle::verify_task_batch(task, &candidates, WORKERS);
    let Some((source, verdict)) = pick_next(candidates, verdicts, &current, &seed_reward) else {
        return 0;
    };
    sources.push(TaggedSource::new(source, SourceOrigin::Cegis));
    checked.push(verdict);
    1
}

#[cfg(test)]
mod tests {
    use super::pbe_sources;
    use crate::neuro_agent::AgentTask;
    use crate::verify_pool_types::{CodeLanguage, VerifyDiagnostic};

    #[test]
    fn synthesizes_rust_body_from_bpc_call_feedback() {
        let task = AgentTask::new(CodeLanguage::Rust, "src/pbe.rs", "pub fn mix(a: i64, b: i64) -> i64");
        let diagnostic = VerifyDiagnostic {
            code: "E-ORACLE-TEST".to_owned(),
            message: "rust tests failed: 0/1 passed; failed=oracle_boundary_0; assertion failed: bpc_call=mix(7, 2) | left: 9 | right: 14".to_owned(),
            start: 0,
            end: 1,
            penalty_milli: -4000,
            syntax: false,
            progress_milli: 0,
        };
        let sources = pbe_sources(&task, &[diagnostic]);
        assert!(sources.iter().any(|item| item.contains("a * b")), "{sources:?}");
    }
}
