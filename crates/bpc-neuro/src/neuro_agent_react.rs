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
use crate::neuro_agent_react_reward::candidate_dense_reward;
use crate::neuro_agent_react_util::{one_line, trace_repairs};
use crate::neuro_agent_semantic::semantic_summary;
use crate::neuro_agent_setup_cache::{CachedSetup, ReactSetup};
use crate::vault_bridge::vault_slice_for;
use crate::verify_pool::best_index;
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

fn setup_react(root: &Path, task: &AgentTask, brain: &BrainModel) -> ReactSetup {
    let tokenizer = CodeTokenizer::seeded();
    let attention = crate::gpu_resident::attention();
    let key = crate::neuro_agent_setup_cache::setup_key(root, task);
    if let Some(cached) = crate::neuro_agent_setup_cache::get(&key) {
        return crate::neuro_agent_setup_cache::assemble(cached, tokenizer, attention);
    }
    let mut meta = AgentMeta::default();
    let (slice, plan) = query_and_plan(root, task, &mut meta);
    let base_context =
        crate::vault_l6::merged_context(root, task, &slice.context, &mut meta.trace);
    let bottom_up = crate::bottom_up_steps::synthesize_bottom_up(
        root,
        task,
        brain,
        &tokenizer,
        attention,
        &base_context,
        &mut meta,
    );
    let vault_text = if bottom_up.context.trim().is_empty() {
        base_context
    } else {
        format!("{base_context}\n{}", bottom_up.context)
    };
    let edit_base = crate::neuro_agent_edit::read_edit_base(root, task);
    let cached = CachedSetup {
        meta,
        plan,
        vault_text,
        helper_source: bottom_up.helper_source,
        pipeline: bottom_up.pipeline,
        edit_base,
    };
    crate::neuro_agent_setup_cache::store(key, cached.clone());
    crate::neuro_agent_setup_cache::assemble(cached, tokenizer, attention)
}

fn apply_grpo_update(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: &[crate::neuro_agent_origin::TaggedSource],
    checked: &[crate::verify_pool_types::Reward],
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    meta: &mut AgentMeta,
) -> crate::grpo::GrpoReport {
    let mut samples: Vec<(i32, String)> = sources
        .iter()
        .zip(checked.iter())
        .map(|(item, reward)| {
            (
                candidate_dense_reward(task, plan, &item.source, reward),
                item.source.clone(),
            )
        })
        .collect();
    samples.sort_by_key(|item| std::cmp::Reverse(item.0));
    if task.language == crate::verify_pool_types::CodeLanguage::BPlus && samples.len() < 8 {
        if let Some((_, top)) = samples.first().cloned() {
            let pool = crate::cegis_bplus::expand_group(task, &top, 6);
            let verdicts = crate::iron_oracle::verify_task_batch(task, &pool, 4);
            for (source, reward) in pool.into_iter().zip(verdicts) {
                let dense = candidate_dense_reward(task, plan, &source, &reward);
                samples.push((dense, source));
            }
            samples.sort_by_key(|item| std::cmp::Reverse(item.0));
        }
    }
    samples.truncate(crate::grpo::GROUP_SIZE);
    meta.token_count = samples.iter().map(|(_, source)| source.len()).sum();
    let group: Vec<crate::grpo::GrpoSample> = samples
        .into_iter()
        .map(|(reward_milli, source)| crate::grpo::GrpoSample {
            source,
            reward_milli,
        })
        .collect();
    let report = crate::grpo::grpo_update(brain, tokenizer, &group, 8);
    meta.trace.push(format!(
        "GRPO group={} mean_reward={} advantage_sum={} ops={} updates={} backend={}",
        report.group,
        report.mean_reward_milli,
        report.advantage_sum,
        report.ops,
        report.updates,
        report.backend
    ));
    report
}

fn generation_round(
    generation: &GenerationRequest<'_>,
    buffers: &mut ReactBuffers,
    iteration: usize,
    meta: &mut AgentMeta,
) -> (
    Vec<crate::neuro_agent_origin::TaggedSource>,
    Vec<crate::verify_pool_types::Reward>,
    usize,
    bool,
) {
    let gpu_start = Instant::now();
    let previous = (!buffers.last_code.is_empty()).then_some(buffers.last_code.as_str());
    let (backend, mut sources, repaired_before) = prepare_sources(
        generation,
        &buffers.feedback_text,
        &buffers.feedback,
        previous,
        buffers.last_origin,
        iteration,
        meta,
    );
    meta.gpu_ms = meta.gpu_ms.saturating_add(elapsed_ms(gpu_start));
    buffers.last_backend = backend;
    let verify_start = Instant::now();
    let (checked, repaired_inline) =
        repair_and_verify(generation.task, generation.plan, &mut sources);
    meta.verify_ms = meta.verify_ms.saturating_add(elapsed_ms(verify_start));
    (sources, checked, repaired_before, repaired_inline)
}

pub fn run_react(
    root: &Path,
    task: &AgentTask,
    brain: &mut BrainModel,
) -> Result<AgentOutcome> {
    let setup = setup_react(root, task, brain);
    let ReactSetup { tokenizer, attention, mut meta, plan, vault_text, helper_source, pipeline, edit_base } = setup;
    let started = Instant::now();
    crate::neuro_agent_snn::set_exploration_scale(1000);
    let mut buffers = ReactBuffers::default();
    let mut stall: Option<(i32, i64)> = None;
    let iterations = task.iterations.clamp(1, 8);
    for iteration in 0..iterations {
        buffers.executed = iteration.saturating_add(1);
        let generation = GenerationRequest {
            task,
            plan: &plan,
            brain,
            tokenizer: &tokenizer,
            attention,
            vault: &vault_text,
            helpers: &helper_source,
            pipeline: &pipeline,
            edit_base: edit_base.as_deref(),
        };
        let (mut sources, mut checked, repaired_before, repaired_inline) =
            generation_round(&generation, &mut buffers, iteration, &mut meta);
        let cegis_added = crate::cegis_bplus::augment(task, &mut sources, &mut checked);
        if cegis_added > 0 {
            meta.trace
                .push(format!("CEGIS local_search added={cegis_added}"));
        }
        let rust_cegis = crate::cegis_rust::augment(task, &mut sources, &mut checked);
        if rust_cegis > 0 {
            meta.trace.push(format!("CEGIS rust added={rust_cegis}"));
        }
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
        let report = apply_grpo_update(task, &plan, &sources, &checked, brain, &tokenizer, &mut meta);
        buffers.last_updates = report.updates;
        if report.advantage_sum == 0 && !best_reward.passed {
            crate::neuro_agent_snn::bump_exploration_scale(700);
        }
        let stall_key = (report.mean_reward_milli, report.advantage_sum);
        meta.trace.push(format!(
            "Verify iteration={} reward={} passed={} semantic={}",
            iteration.saturating_add(1),
            best_reward.value_milli,
            best_reward.passed,
            meta.semantic
        ));
        trace_repairs(&mut meta, iteration, repaired_before, repaired_inline);
        if best_reward.passed {
            crate::neuro_agent_snn::set_exploration_scale(1000);
            if buffers.last_origin.label() != "nn" {
                crate::cegis_sft::refine(
                    task,
                    brain,
                    &tokenizer,
                    attention,
                    &vault_text,
                    &buffers.feedback_text,
                    &best_source,
                    &mut meta.trace,
                );
            }
            return finish_success(root, task, &mut meta, started, iteration, &best_source, &buffers);
        }
        if stall == Some(stall_key) {
            meta.trace.push(format!(
                "EarlyStop iteration={} mean_reward={} advantage_sum={}",
                iteration.saturating_add(1),
                stall_key.0,
                stall_key.1
            ));
            break;
        }
        stall = Some(stall_key);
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
