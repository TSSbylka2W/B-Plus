use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::{AgentMeta, AgentOutcome, AgentTask};
use crate::neuro_agent_finish::failure_outcome;
use crate::neuro_agent_oracle_flow::repair_and_verify;
use crate::neuro_agent_plan::{TaskPlan, plan_task, vault_query_for};
use crate::neuro_agent_prepare::{GenerationRequest, prepare_sources};
use crate::neuro_agent_react_state::{
    ReactBuffers, elapsed_ms, failure_draft, finish_success, note_iteration_failure,
};
use crate::neuro_agent_react_util::{one_line, trace_repairs};
use crate::neuro_agent_semantic::semantic_summary;
use crate::spiking_attention::SpikingAttention;
use crate::vault_bridge::vault_slice_for;
use crate::verify_pool::{best_index, dense_reward_vectors};
use crate::Result;
use std::path::Path;
use std::time::Instant;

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

struct ReactSetup {
    tokenizer: CodeTokenizer,
    attention: Option<SpikingAttention>,
    meta: AgentMeta,
    plan: TaskPlan,
    vault_text: String,
    helper_source: String,
    pipeline: String,
    edit_base: Option<String>,
}

fn setup_react(root: &Path, task: &AgentTask, brain: &BrainModel) -> ReactSetup {
    let tokenizer = CodeTokenizer::seeded();
    let attention = SpikingAttention::new().ok();
    let mut meta = AgentMeta::default();
    let (slice, plan) = query_and_plan(root, task, &mut meta);
    let base_context =
        crate::vault_l6::merged_context(root, task, &slice.context, &mut meta.trace);
    let bottom_up = crate::bottom_up_steps::synthesize_bottom_up(
        root,
        task,
        brain,
        &tokenizer,
        attention.as_ref(),
        &base_context,
        &mut meta,
    );
    let vault_text = if bottom_up.context.trim().is_empty() {
        base_context
    } else {
        format!("{base_context}\n{}", bottom_up.context)
    };
    let edit_base = crate::neuro_agent_edit::read_edit_base(root, task);
    ReactSetup {
        tokenizer,
        attention,
        meta,
        plan,
        vault_text,
        helper_source: bottom_up.helper_source,
        pipeline: bottom_up.pipeline,
        edit_base,
    }
}

fn apply_itl_update(
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    source: &str,
    reward: &crate::verify_pool_types::Reward,
    meta: &mut AgentMeta,
) -> usize {
    let decision = crate::itl_rstdp::assess_reward(reward);
    let (tokens, mut token_rewards) = dense_reward_vectors(tokenizer, source, reward);
    if !reward.passed {
        crate::itl_rstdp::gradient_token_rewards(&mut token_rewards, decision.reward_milli);
    }
    meta.token_count = tokens.len();
    if decision.admitted {
        meta.trace.push(format!(
            "ITL-RSTDP admitted risk={} gradient={}",
            decision.risk_milli, decision.reward_milli
        ));
        crate::gpu_brain::apply_token_rewards(brain, &tokens, &tokens, &token_rewards)
    } else {
        meta.trace.push(format!(
            "ITL-RSTDP blocked risk={} progress={} syntax_errors={}",
            decision.risk_milli, reward.progress_milli, reward.syntax_errors
        ));
        0
    }
}

pub fn run_react(
    root: &Path,
    task: &AgentTask,
    brain: &mut BrainModel,
) -> Result<AgentOutcome> {
    let setup = setup_react(root, task, brain);
    let ReactSetup {
        tokenizer,
        attention,
        mut meta,
        plan,
        vault_text,
        helper_source,
        pipeline,
        edit_base,
    } = setup;
    let started = Instant::now();
    let mut buffers = ReactBuffers::default();
    let iterations = task.iterations.clamp(1, 8);
    for iteration in 0..iterations {
        buffers.executed = iteration.saturating_add(1);
        let generation = GenerationRequest {
            task,
            plan: &plan,
            brain,
            tokenizer: &tokenizer,
            attention: attention.as_ref(),
            vault: &vault_text,
            helpers: &helper_source,
            pipeline: &pipeline,
            edit_base: edit_base.as_deref(),
        };
        let gpu_start = Instant::now();
        let previous = (!buffers.last_code.is_empty()).then_some(buffers.last_code.as_str());
        let (backend, mut sources, repaired_before) = prepare_sources(
            &generation,
            &buffers.feedback_text,
            &buffers.feedback,
            previous,
            buffers.last_origin,
            iteration,
            &mut meta,
        );
        meta.gpu_ms = meta.gpu_ms.saturating_add(elapsed_ms(gpu_start));
        buffers.last_backend = backend;
        let verify_start = Instant::now();
        let (checked, repaired_inline) = repair_and_verify(task, &plan, &mut sources);
        meta.verify_ms = meta.verify_ms.saturating_add(elapsed_ms(verify_start));
        meta.trace.push(format!("VerifyPool candidates={}", sources.len()));
        let Some(best) = best_index(&checked) else {
            if buffers.last_diag.trim().is_empty() {
                "E-FILTER: no candidates passed static contract/semantic filter"
                    .clone_into(&mut buffers.last_diag);
            }
            break;
        };
        let best_reward = checked.get(best).cloned().unwrap_or_default();
        let best_entry = sources.get(best).cloned().unwrap_or_default();
        let best_source = best_entry.source;
        buffers.last_origin = best_entry.origin;
        buffers.last_origin.label().clone_into(&mut meta.solved_by);
        buffers.last_reward = best_reward.value_milli;
        meta.semantic = semantic_summary(&plan, &best_source);
        meta.semantic_passed = meta.semantic.starts_with("ok:");
        apply_optimization_meta(task, &plan, &best_source, &mut meta);
        buffers.last_updates =
            apply_itl_update(brain, &tokenizer, &best_source, &best_reward, &mut meta);
        meta.trace.push(format!(
            "Verify iteration={} reward={} passed={} semantic={}",
            iteration.saturating_add(1),
            best_reward.value_milli,
            best_reward.passed,
            meta.semantic
        ));
        trace_repairs(&mut meta, iteration, repaired_before, repaired_inline);
        if best_reward.passed {
            return finish_success(
                root,
                task,
                &mut meta,
                started,
                iteration,
                &best_source,
                &buffers,
            );
        }
        if note_iteration_failure(
            &sources,
            &checked,
            iteration,
            &best_source,
            &mut meta,
            &mut buffers,
        ) {
            break;
        }
    }
    meta.elapsed_ms = elapsed_ms(started);
    Ok(failure_outcome(task, failure_draft(buffers), &meta))
}
