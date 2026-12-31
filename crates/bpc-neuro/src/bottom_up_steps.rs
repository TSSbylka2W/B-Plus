use std::fmt::Write as _;

use crate::batch_width;
use crate::bottom_up_micro::{MicroCycle, body_hash, run_micro_cycle};
pub use crate::bottom_up_micro::MicroResult;
use crate::bottom_up_plan::plan_micro_steps;
use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::{AgentMeta, AgentTask};
use crate::spiking_attention::SpikingAttention;
use std::path::Path;

const MICRO_WORKERS: usize = 4;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BottomUpContext {
    pub results: Vec<MicroResult>,
    pub signatures: Vec<String>,
    pub context: String,
    pub helper_source: String,
    pub pipeline: String,
}

fn store_and_context(
    root: &Path,
    task: &AgentTask,
    outcome: &mut BottomUpContext,
    result: &MicroResult,
    index: usize,
) {
    if !result.verified {
        return;
    }
    if crate::vault_bridge_opt::store_function_signature(
        root,
        &task.target_file,
        task.language,
        index.saturating_add(1000),
        &result.signature,
    )
    .is_ok()
    {
        outcome.signatures.push(result.signature.clone());
        let _ = write!(
            outcome.context,
            "\nverified_helper_signature: {}\n",
            result.signature
        );
    }
    if !outcome.helper_source.is_empty() {
        outcome.helper_source.push('\n');
    }
    outcome.helper_source.push_str(&result.source);
    if !outcome.helper_source.ends_with('\n') {
        outcome.helper_source.push('\n');
    }
}

fn run_steps(
    cycle: &MicroCycle<'_>,
    task: &AgentTask,
    steps: &[crate::bottom_up_plan::MicroStep],
) -> Vec<Option<MicroResult>> {
    let mut results: Vec<Option<MicroResult>> = vec![None; steps.len()];
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(steps.len());
        for (index, step) in steps.iter().enumerate() {
            handles.push(scope.spawn(move || {
                (index, run_micro_cycle(cycle, task, step, index, &[], ""))
            }));
        }
        for handle in handles {
            if let Ok((index, result)) = handle.join()
                && let Some(slot) = results.get_mut(index)
            {
                *slot = Some(result);
            }
        }
    });
    results
}

fn failure_text(result: &MicroResult) -> String {
    let text = result.diagnostics.trim();
    if text.is_empty() {
        format!("{} failed verification", result.signature)
    } else {
        text.chars().take(400).collect()
    }
}

fn duplicate_body(result: &MicroResult, accepted: &[u64]) -> bool {
    result.verified
        && body_hash(&result.source).is_some_and(|hash| accepted.contains(&hash))
}

fn resolve_results(
    cycle: &MicroCycle<'_>,
    task: &AgentTask,
    steps: &[crate::bottom_up_plan::MicroStep],
    slots: Vec<Option<MicroResult>>,
) -> Vec<MicroResult> {
    let mut accepted: Vec<u64> = Vec::new();
    let mut context = String::new();
    let mut out = Vec::with_capacity(steps.len());
    for (index, slot) in slots.into_iter().enumerate() {
        let Some(step) = steps.get(index) else {
            continue;
        };
        let mut result = slot.unwrap_or_else(|| MicroResult {
            signature: step.signature.clone(),
            ..MicroResult::default()
        });
        if duplicate_body(&result, &accepted) {
            result = run_micro_cycle(cycle, task, step, index, &accepted, &context);
            if duplicate_body(&result, &accepted)
                || (!result.verified && result.diagnostics.trim().is_empty())
            {
                result.verified = false;
                "E0531: duplicate function body rejected"
                    .clone_into(&mut result.diagnostics);
            }
        }
        if !result.verified && !context.is_empty() {
            let retry = run_micro_cycle(cycle, task, step, index, &accepted, &context);
            let retry_duplicate = duplicate_body(&retry, &accepted);
            if retry.verified && !retry_duplicate {
                result = retry;
            }
        }
        if result.verified {
            if let Some(hash) = body_hash(&result.source) {
                accepted.push(hash);
            }
        } else {
            if !context.is_empty() {
                context.push('\n');
            }
            let addition = format!("{}: {}", result.signature, failure_text(&result));
            context.extend(addition.chars().take(600));
        }
        out.push(result);
    }
    out
}

pub fn synthesize_bottom_up(
    root: &Path,
    task: &AgentTask,
    brain: &BrainModel,
    tokenizer: &CodeTokenizer,
    attention: Option<&SpikingAttention>,
    vault: &str,
    meta: &mut AgentMeta,
) -> BottomUpContext {
    let steps = plan_micro_steps(task);
    let mut outcome = BottomUpContext::default();
    if steps.is_empty() {
        return outcome;
    }
    let gpu = batch_width::gpu_ready(
        attention.is_some(),
        brain.shape.layers,
        brain.shape.neurons,
        tokenizer.len(),
    );
    let workers = steps.len().clamp(1, MICRO_WORKERS);
    let verify_workers = (crate::verify_pool::DEFAULT_WORKERS / workers).max(1);
    let cycle = MicroCycle {
        brain,
        tokenizer,
        attention,
        vault,
        gpu,
        verify_workers,
    };
    let results = run_steps(&cycle, task, &steps);
    meta.trace.push(format!(
        "BottomUp workers={} steps={} gpu={} verify_workers={}",
        workers,
        steps.len(),
        gpu,
        verify_workers
    ));
    let results = resolve_results(&cycle, task, &steps, results);
    for (index, result) in results.into_iter().enumerate() {
        if !result.verified && !result.diagnostics.trim().is_empty() {
            let _ = write!(
                outcome.context,
                "\nbottom_up_step_error: {} {}\n",
                result.signature,
                failure_text(&result)
            );
            meta.trace.push(format!(
                "BottomUp step_error={} {}",
                result.signature,
                failure_text(&result)
            ));
        }
        store_and_context(root, task, &mut outcome, &result, index);
        meta.trace.push(format!(
            "BottomUp step={} name={} verified={} band={} lines={} progress={}",
            index.saturating_add(1),
            steps[index].name,
            result.verified,
            result.in_band,
            result.lines,
            result.progress_milli
        ));
        outcome.results.push(result);
    }
    if let Some(pipeline) = crate::bottom_up_pipeline::compose_pipeline(task, &outcome.results) {
        meta.trace.push(format!(
            "BottomUp pipeline=composed bytes={}",
            pipeline.len()
        ));
        outcome.pipeline = pipeline;
    } else {
        outcome.helper_source.clear();
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::synthesize_bottom_up;
    use crate::brain_model::{BrainModel, BrainShape};
    use crate::code_tokenizer::CodeTokenizer;
    use crate::neuro_agent::{AgentMeta, AgentTask};
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn micro_cycle_traces_steps_and_verifies_candidates() {
        let root = std::env::temp_dir().join(format!("bpc-bottom-steps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let Some(shape) = BrainShape::new(16, 1).ok() else {
            return;
        };
        let Ok(brain) = BrainModel::new(shape) else {
            return;
        };
        let tokenizer = CodeTokenizer::seeded();
        let task = AgentTask::new(
            CodeLanguage::Rust,
            "src/frame.rs",
            "pub fn frame_calc(header: i64, payload: i64) -> i64",
        )
        .with_spec(
            "Magic nibble is header & 15 and must equal 8. Version is header >> 4 and must equal 2. Length is header >> 8 and must be at most 256. Result combines length, flags and checksum.",
        );
        let mut meta = AgentMeta::default();
        let outcome = synthesize_bottom_up(
            &root,
            &task,
            &brain,
            &tokenizer,
            None,
            "",
            &mut meta,
        );
        assert!(outcome.results.len() >= 2, "{:?}", meta.trace);
        assert_eq!(
            meta.trace
                .iter()
                .filter(|line| line.starts_with("BottomUp step="))
                .count(),
            outcome.results.len()
        );
        assert!(
            meta.trace
                .iter()
                .any(|line| line.starts_with("BottomUp workers=")),
            "{:?}",
            meta.trace
        );
        assert!(
            outcome
                .results
                .iter()
                .all(|item| !item.verified || item.lines >= 1),
            "{:?}",
            meta.trace
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn normalized_body_hash_ignores_layout_and_comments() {
        let first = "fn step(prev: i64) -> i64 {\n    let total: i64 = prev + 1\n    return total\n}\n";
        let second = "fn other(prev: i64) -> i64 { /* same */\n let total:i64=prev+1\n return total // tail\n}";
        let third = "fn other(prev: i64) -> i64 {\n    return prev + 2\n}\n";
        assert_eq!(
            crate::bottom_up_micro::body_hash(first),
            crate::bottom_up_micro::body_hash(second)
        );
        assert_ne!(
            crate::bottom_up_micro::body_hash(first),
            crate::bottom_up_micro::body_hash(third)
        );
    }
}
