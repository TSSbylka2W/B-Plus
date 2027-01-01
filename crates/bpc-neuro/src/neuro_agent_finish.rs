use crate::neuro_agent::{AgentMeta, AgentOutcome, AgentTask};
use crate::vault_bridge::{VaultUpdate, update_after_reward};
use crate::{NeuroError, Result};
use std::path::Path;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FailureDraft {
    pub iterations: usize,
    pub reward_milli: i32,
    pub diagnostics: String,
    pub code: String,
    pub backend: String,
    pub stdp_updates: usize,
}

pub fn write_target(root: &Path, target: &str, source: &str) -> Result<String> {
    let path = crate::safety_guard::resolve_target(root, target);
    crate::safety_guard::guard_write(root, &path, source).map_err(NeuroError::Io)?;
    Ok(path.to_string_lossy().into_owned())
}

fn apply_meta(outcome: &mut AgentOutcome, meta: &AgentMeta) {
    outcome.vault_query.clone_from(&meta.vault_query);
    outcome.vault_nodes = meta.vault_nodes;
    outcome.vault_context.clone_from(&meta.vault_context);
    outcome.plan.clone_from(&meta.plan);
    outcome.trace.clone_from(&meta.trace);
    outcome.semantic.clone_from(&meta.semantic);
    outcome.semantic_passed = meta.semantic_passed;
    outcome.solved_by.clone_from(&meta.solved_by);
    outcome
        .optimization_formulas
        .clone_from(&meta.optimization_formulas);
    outcome
        .optimizations_applied
        .clone_from(&meta.optimizations_applied);
    outcome.baseline_cost = meta.baseline_cost;
    outcome.optimized_cost = meta.optimized_cost;
    outcome.elapsed_ms = meta.elapsed_ms;
    outcome.vault_ms = meta.vault_ms;
    outcome.gpu_ms = meta.gpu_ms;
    outcome.verify_ms = meta.verify_ms;
    outcome.token_count = meta.token_count;
    outcome.prompt_tokens.clone_from(&meta.prompt_tokens);
    let tokens = u64::try_from(meta.token_count).unwrap_or(u64::MAX);
    outcome.tok_s = tokens
        .saturating_mul(1000)
        .checked_div(meta.elapsed_ms)
        .unwrap_or(0);
}

pub fn failure_outcome(task: &AgentTask, draft: FailureDraft, meta: &AgentMeta) -> AgentOutcome {
    let mut outcome = AgentOutcome {
        success: false,
        iterations: draft.iterations,
        batch: task.batch,
        best_reward_milli: draft.reward_milli,
        diagnostics: draft.diagnostics,
        code: draft.code,
        written_path: String::new(),
        backend: draft.backend,
        stdp_updates: draft.stdp_updates,
        vault_update: VaultUpdate::default(),
        ..AgentOutcome::default()
    };
    apply_meta(&mut outcome, meta);
    outcome
}

pub struct SuccessInput<'a> {
    pub iteration: usize,
    pub source: &'a str,
    pub backend: String,
    pub updates: usize,
    pub reward_milli: i32,
}

pub fn complete_success(
    root: &Path,
    task: &AgentTask,
    meta: &AgentMeta,
    input: SuccessInput<'_>,
) -> Result<AgentOutcome> {
    let written_path = if task.write_target {
        write_target(root, &task.target_file, input.source)?
    } else {
        String::new()
    };
    let vault_start = std::time::Instant::now();
    let vault_update = update_after_reward(
        root,
        &task.target_file,
        task.language,
        input.source,
        input.reward_milli,
    )?;
    let vault_finish_ms = vault_start.elapsed().as_millis();
    let bottom_start = std::time::Instant::now();
    let bottom_up = crate::bottom_up::process_success(root, task, input.source);
    if crate::neuro_agent_origin::bench_trace() {
        eprintln!(
            "timing finish vault_ms={vault_finish_ms} bottom_ms={}",
            bottom_start.elapsed().as_millis()
        );
    }
    if task.optimize && !meta.optimizations_applied.is_empty() {
        let _ = crate::vault_bridge_opt::record_optimization(
            root,
            &task.target_file,
            task.seed_source.as_deref().unwrap_or(""),
            input.source,
            &meta.optimizations_applied,
            input.reward_milli,
        );
    }
    let mut outcome = AgentOutcome {
        success: true,
        iterations: input.iteration.saturating_add(1),
        batch: task.batch,
        best_reward_milli: input.reward_milli,
        diagnostics: String::new(),
        code: input.source.to_owned(),
        written_path,
        backend: input.backend,
        stdp_updates: input.updates,
        vault_update,
        bottom_up_functions: bottom_up.functions,
        bottom_up_verified: bottom_up.verified,
        bottom_up_stored: bottom_up.stored,
        ..AgentOutcome::default()
    };
    apply_meta(&mut outcome, meta);
    Ok(outcome)
}
