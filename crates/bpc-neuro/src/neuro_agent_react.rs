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

struct ReactSetup {
    tokenizer: CodeTokenizer,
    attention: Option<&'static SpikingAttention>,
    meta: AgentMeta,
    plan: TaskPlan,
    vault_text: String,
    helper_source: String,
    pipeline: String,
    edit_base: Option<String>,
}

fn setup_react(root: &Path, task: &AgentTask, brain: &BrainModel) -> ReactSetup {
    let tokenizer = CodeTokenizer::seeded();
    let attention = crate::gpu_resident::attention();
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

fn semantic_diagnostics_clean(reward: &crate::verify_pool_types::Reward) -> bool {
    !reward
        .diagnostics
        .iter()
        .any(|diag| diag.code.contains("E0532") || diag.code.contains("E0308"))
}

fn signature_params(signature: &str) -> Vec<String> {
    let Some(open) = signature.find('(') else {
        return Vec::new();
    };
    let Some(close_rel) = signature.get(open..).and_then(|text| text.find(')')) else {
        return Vec::new();
    };
    let close = open.saturating_add(close_rel);
    let inner = signature.get(open.saturating_add(1)..close).unwrap_or("");
    inner
        .split(',')
        .filter_map(|part| {
            let head = part.split(':').next()?.trim();
            let raw = head.split_whitespace().last()?.trim();
            let name = raw.trim_start_matches('&').trim();
            (!name.is_empty()).then(|| name.to_owned())
        })
        .collect()
}

fn word_used(body: &str, name: &str) -> bool {
    body.split(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .any(|token| token == name)
}

fn unused_param_count(task: &AgentTask, source: &str) -> usize {
    let params = signature_params(&task.signature);
    let body = source.find('{').map_or("", |index| source.get(index..).unwrap_or(""));
    params.iter().filter(|name| word_used(body, name)).count()
}

fn numeric_tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    for character in text.chars() {
        if character.is_ascii_digit() {
            current.push(character);
        } else if !current.is_empty() {
            if !out.contains(&current) {
                out.push(current.clone());
            }
            current.clear();
        }
    }
    if !current.is_empty() && !out.contains(&current) {
        out.push(current);
    }
    out
}

fn structure_feature_count(plan: &TaskPlan, source: &str) -> usize {
    let body = source.find('{').map_or("", |index| source.get(index..).unwrap_or(""));
    let mut plan_numbers: Vec<String> = Vec::new();
    for text in plan.constants.iter().chain(plan.conditions.iter()) {
        for token in numeric_tokens(text) {
            if !plan_numbers.contains(&token) {
                plan_numbers.push(token);
            }
        }
    }
    let matched = plan_numbers
        .iter()
        .filter(|token| word_used(body, token))
        .count();
    let literals = numeric_tokens(body).len().min(8);
    let branch = usize::from(body.contains("if ") || body.contains("when ") || body.contains("match "));
    let looping = usize::from(body.contains("for ") || body.contains("while ") || body.contains("loop "));
    matched.min(8).saturating_add(literals).saturating_add(branch).saturating_add(looping)
}

fn candidate_dense_reward(
    task: &AgentTask,
    plan: &TaskPlan,
    source: &str,
    reward: &crate::verify_pool_types::Reward,
) -> i32 {
    let stub = crate::neuro_agent_filter::stub_source(task, plan, source);
    let compiled = reward.passed || reward.progress_milli >= 100;
    let syntax_clean = reward.syntax_errors == 0;
    let typecheck_clean = compiled && syntax_clean && semantic_diagnostics_clean(reward);
    let ratio = if reward.passed {
        1000
    } else if compiled {
        i32::try_from(
            i64::from(reward.progress_milli.saturating_sub(100))
                .saturating_mul(1000)
                .div_euclid(750)
                .clamp(0, 1000),
        )
        .unwrap_or(0)
    } else {
        0
    };
    let params_used = unused_param_count(task, source);
    let structure_hits = structure_feature_count(plan, source);
    crate::grpo::granular_reward_milli(
        stub,
        syntax_clean,
        typecheck_clean,
        reward.passed,
        ratio,
        params_used,
        structure_hits,
    )
}

fn apply_grpo_update(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: &[crate::neuro_agent_origin::TaggedSource],
    checked: &[crate::verify_pool_types::Reward],
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    meta: &mut AgentMeta,
) -> usize {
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
    report.updates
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
            attention,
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
        let (mut checked, repaired_inline) = repair_and_verify(task, &plan, &mut sources);
        meta.verify_ms = meta.verify_ms.saturating_add(elapsed_ms(verify_start));
        let cegis_added = crate::cegis_bplus::augment(task, &mut sources, &mut checked);
        if cegis_added > 0 {
            meta.trace
                .push(format!("CEGIS local_search added={cegis_added}"));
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
        buffers.last_updates = apply_grpo_update(task, &plan, &sources, &checked, brain, &tokenizer, &mut meta);
        meta.trace.push(format!(
            "Verify iteration={} reward={} passed={} semantic={}",
            iteration.saturating_add(1),
            best_reward.value_milli,
            best_reward.passed,
            meta.semantic
        ));
        trace_repairs(&mut meta, iteration, repaired_before, repaired_inline);
        if best_reward.passed {
            return finish_success(root, task, &mut meta, started, iteration, &best_source, &buffers);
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
