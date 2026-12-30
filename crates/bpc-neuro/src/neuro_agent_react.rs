use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::{AgentMeta, AgentOutcome, AgentTask, verify_with_test};
use crate::neuro_agent_codegen::{CodeGenRequest, generate_sources};
use crate::neuro_agent_finish::{
    FailureDraft, SuccessInput, complete_success, failure_outcome,
};
use crate::neuro_agent_gen::repair_source;
use crate::neuro_agent_plan::{TaskPlan, plan_task, vault_query_for};
use crate::neuro_agent_react_util::{
    cargo_failure, dedup_sources, next_feedback, one_line, trace_repairs,
};
use crate::neuro_agent_semantic::{semantic_gate, semantic_summary};
use crate::spiking_attention::SpikingAttention;
use crate::vault_bridge::vault_slice_for;
use crate::verify_pool::{
    best_index, default_workers, dense_reward_vectors, verify_batch, verify_one,
};
use crate::verify_pool_types::{Reward, VerifyDiagnostic, VerifyRequest};
use crate::Result;
use std::path::Path;
use std::time::Instant;

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

struct GenerationRequest<'a> {
    task: &'a AgentTask,
    plan: &'a TaskPlan,
    brain: &'a BrainModel,
    tokenizer: &'a CodeTokenizer,
    attention: Option<&'a SpikingAttention>,
    vault: &'a str,
    edit_base: Option<&'a str>,
}

fn query_and_plan(
    root: &Path,
    task: &AgentTask,
    meta: &mut AgentMeta,
) -> (crate::vault_bridge::VaultSlice, TaskPlan) {
    let vault_start = Instant::now();
    let query = vault_query_for(task);
    let slice = vault_slice_for(root, &task.target_file, &query);
    meta.vault_ms = meta.vault_ms.saturating_add(elapsed_ms(vault_start));
    meta.vault_query.clone_from(&query);
    meta.vault_nodes = slice.selected_nodes;
    meta.vault_context.clone_from(&slice.context);
    meta.trace.push(format!(
        "QueryVault query=\"{}\" nodes={} neighbors={} context_chars={}",
        one_line(&query, 180),
        slice.selected_nodes,
        slice.neighbors.len(),
        slice.context.len()
    ));
    let plan = plan_task(task, &slice.context);
    meta.plan = plan.summary();
    meta.trace.push(format!("Plan {}", one_line(&meta.plan.join(" | "), 420)));
    (slice, plan)
}

fn prepare_sources(
    generation: &GenerationRequest<'_>,
    feedback_text: &str,
    feedback: &[VerifyDiagnostic],
    iteration: usize,
    meta: &mut AgentMeta,
) -> (String, Vec<String>, usize) {
    let request = CodeGenRequest {
        task: generation.task,
        plan: generation.plan,
        vault: generation.vault,
        feedback: feedback_text,
        brain: generation.brain,
        tokenizer: generation.tokenizer,
        attention: generation.attention,
        batch: generation.task.batch,
        salt: iteration.saturating_mul(31),
    };
    let (backend, generated) = generate_sources(&request);
    let mut sources = dedup_sources(generated);
    let mut repaired_before = 0_usize;
    for source in &mut sources {
        let repaired = repair_source(source, feedback, &generation.task.signature);
        if repaired != *source {
            *source = repaired;
            repaired_before = repaired_before.saturating_add(1);
        }
    }
    if let Some(base) = generation.edit_base {
        for source in &mut sources {
            *source = crate::neuro_agent_edit::apply_edit(base, generation.task, source);
        }
        meta.trace.push(format!(
            "Edit mode={} base_bytes={} candidates={}",
            generation.task.edit_mode.label(),
            base.len(),
            sources.len()
        ));
    }
    meta.trace.push(format!(
        "CodeGen iteration={} backend={} candidates={} repaired_prev={} query_chars={}",
        iteration.saturating_add(1),
        backend,
        sources.len(),
        repaired_before,
        generation.vault.len()
    ));
    (backend, sources, repaired_before)
}

fn repair_and_verify(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: &mut [String],
) -> (Vec<Reward>, bool) {
    let requests: Vec<VerifyRequest> = sources
        .iter()
        .map(|source| VerifyRequest::new(task.language, &task.target_file, source))
        .collect();
    let rewards = verify_batch(&requests, default_workers());
    let mut checked = Vec::with_capacity(sources.len());
    let mut repaired_inline = false;
    for (index, mut reward) in rewards.into_iter().enumerate() {
        let Some(source_slot) = sources.get_mut(index) else {
            continue;
        };
        if !reward.passed {
            let repaired = repair_source(source_slot, &reward.diagnostics, &task.signature);
            if repaired != *source_slot {
                let request = VerifyRequest::new(task.language, &task.target_file, &repaired);
                let candidate = verify_one(&request);
                if candidate.passed || candidate.value_milli >= reward.value_milli {
                    *source_slot = repaired;
                    reward = candidate;
                    repaired_inline = true;
                }
            }
        }
        let request = VerifyRequest::new(task.language, &task.target_file, source_slot);
        let tested = verify_with_test(task, &request, &reward);
        let gated = semantic_gate(plan, source_slot, &tested);
        let baseline = task.seed_source.as_deref();
        let scored = crate::neuro_agent_opt::efficiency_reward(
            gated,
            task.optimize,
            baseline,
            source_slot,
        );
        checked.push(scored);
    }
    (checked, repaired_inline)
}

fn apply_optimization_meta(
    task: &AgentTask,
    plan: &TaskPlan,
    source: &str,
    meta: &mut AgentMeta,
) {
    let baseline = task.seed_source.as_deref().unwrap_or(source);
    let applied = crate::neuro_agent_opt::optimization_hits(baseline, source);
    meta.optimizations_applied.clone_from(&applied);
    meta.baseline_cost = crate::neuro_agent_opt::estimate_cost(baseline);
    meta.optimized_cost = crate::neuro_agent_opt::estimate_cost(source);
    meta.optimization_formulas.clone_from(&plan.optimization_formulas);
    if !applied.is_empty() {
        meta.trace.push(format!(
            "Optimize applied={} cost={}->{}",
            applied.join(","),
            meta.baseline_cost,
            meta.optimized_cost
        ));
    }
}

fn record_failure(
    best_source: &str,
    text: &str,
    diagnostics: Vec<VerifyDiagnostic>,
    feedback: &mut Vec<VerifyDiagnostic>,
    feedback_text: &mut String,
    last_code: &mut String,
    last_diag: &mut String,
) -> bool {
    let repeated = *last_code == best_source && *last_diag == text;
    *feedback = diagnostics;
    feedback_text.push_str(text);
    if feedback_text.len() > 2048 {
        *feedback_text = feedback_text.chars().take(2048).collect();
    }
    best_source.clone_into(last_code);
    text.clone_into(last_diag);
    repeated
}

pub fn run_react(
    root: &Path,
    task: &AgentTask,
    brain: &mut BrainModel,
) -> Result<AgentOutcome> {
    let tokenizer = CodeTokenizer::seeded();
    let attention = SpikingAttention::new().ok();
    let mut meta = AgentMeta::default();
    let started = Instant::now();
    let (slice, plan) = query_and_plan(root, task, &mut meta);
    let edit_base = crate::neuro_agent_edit::read_edit_base(root, task);
    let mut feedback_text = String::new();
    let mut feedback: Vec<VerifyDiagnostic> = Vec::new();
    let mut last_code = String::new();
    let mut last_diag = String::new();
    let mut last_reward = -4000_i32;
    let mut last_backend = String::from("cpu-reference");
    let mut last_updates = 0_usize;
    let iterations = task.iterations.clamp(1, 8);
    let mut executed = 0_usize;
    for iteration in 0..iterations {
        executed = iteration.saturating_add(1);
        let generation = GenerationRequest {
            task,
            plan: &plan,
            brain,
            tokenizer: &tokenizer,
            attention: attention.as_ref(),
            vault: &slice.context,
            edit_base: edit_base.as_deref(),
        };
        let gpu_start = Instant::now();
        let (backend, mut sources, repaired_before) =
            prepare_sources(&generation, &feedback_text, &feedback, iteration, &mut meta);
        meta.gpu_ms = meta.gpu_ms.saturating_add(elapsed_ms(gpu_start));
        last_backend = backend;
        let verify_start = Instant::now();
        let (checked, repaired_inline) = repair_and_verify(task, &plan, &mut sources);
        meta.verify_ms = meta.verify_ms.saturating_add(elapsed_ms(verify_start));
        let Some(best) = best_index(&checked) else {
            break;
        };
        let best_reward = checked.get(best).cloned().unwrap_or_default();
        let best_source = sources.get(best).cloned().unwrap_or_default();
        last_reward = best_reward.value_milli;
        meta.semantic = semantic_summary(&plan, &best_source);
        meta.semantic_passed = meta.semantic.starts_with("ok:");
        apply_optimization_meta(task, &plan, &best_source, &mut meta);
        let (tokens, token_rewards) = dense_reward_vectors(&tokenizer, &best_source, &best_reward);
        meta.token_count = tokens.len();
        last_updates = brain.apply_token_rewards(&tokens, &tokens, &token_rewards);
        meta.trace.push(format!(
            "Verify iteration={} reward={} passed={} semantic={}", iteration.saturating_add(1),
            best_reward.value_milli, best_reward.passed, meta.semantic
        ));
        trace_repairs(&mut meta, iteration, repaired_before, repaired_inline);
        if best_reward.passed {
            meta.elapsed_ms = elapsed_ms(started);
            let cargo = cargo_failure(
                task, iteration, &best_source, &last_backend, last_updates, &mut meta,
            );
            if let Some(outcome) = cargo {
                return Ok(outcome);
            }
            let input = SuccessInput {
                iteration, source: &best_source, backend: last_backend,
                updates: last_updates, reward_milli: best_reward.value_milli,
            };
            return complete_success(root, task, &meta, input);
        }
        let (diagnostics, text, first_diag) = next_feedback(&checked, &sources);
        meta.trace.push(format!(
            "Fix iteration={} feedback={}",
            iteration.saturating_add(1), one_line(&first_diag, 240)
        ));
        let repeated = record_failure(
            &best_source, &text, diagnostics,
            &mut feedback, &mut feedback_text, &mut last_code, &mut last_diag,
        );
        if repeated {
            break;
        }
    }
    meta.elapsed_ms = elapsed_ms(started);
    let draft = FailureDraft {
        iterations: executed, reward_milli: last_reward, diagnostics: last_diag,
        code: last_code, backend: last_backend, stdp_updates: last_updates,
    };
    Ok(failure_outcome(task, draft, &meta))
}
