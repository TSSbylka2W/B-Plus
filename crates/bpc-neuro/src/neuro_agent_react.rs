use crate::Result;
use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent::{AgentMeta, AgentOutcome, AgentTask};
use crate::neuro_agent_finish::failure_outcome;
use crate::neuro_agent_oracle_flow::repair_and_verify;
use crate::neuro_agent_plan::TaskPlan;
use crate::neuro_agent_prepare::{GenerationRequest, prepare_sources};
use crate::neuro_agent_react_reward::candidate_dense_reward;
use crate::neuro_agent_react_setup::{apply_optimization_meta, query_and_plan};
use crate::neuro_agent_react_state::{
    ReactBuffers, elapsed_ms, failure_draft, finish_success, note_iteration_failure,
};
use crate::neuro_agent_react_util::trace_repairs;
use crate::neuro_agent_semantic::semantic_summary;
use crate::neuro_agent_setup_cache::{CachedSetup, ReactSetup};
use crate::verify_pool::best_index;
use std::path::Path;
use std::time::Instant;

pub fn setup_react(root: &Path, task: &AgentTask, brain: &BrainModel) -> ReactSetup {
    let tokenizer = CodeTokenizer::seeded();
    let attention = crate::gpu_resident::attention();
    let key = crate::neuro_agent_setup_cache::setup_key(root, task);
    if let Some(cached) = crate::neuro_agent_setup_cache::get(&key) {
        return crate::neuro_agent_setup_cache::assemble(cached, tokenizer, attention);
    }
    let mut meta = AgentMeta::default();
    let (slice, plan) = query_and_plan(root, task, &mut meta);
    let base_context = crate::vault_l6::merged_context(root, task, &slice.context, &mut meta.trace);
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
    crate::neuro_agent_elite::elite_merge(task, &mut samples);
    samples.sort_by_key(|item| std::cmp::Reverse(item.0));
    if samples.len() < 8
        && let Some((_, top)) = samples.first().cloned()
    {
        let feedback = sources
            .iter()
            .position(|item| item.source == top)
            .and_then(|index| checked.get(index))
            .map_or_default(|reward| {
                reward
                    .diagnostics
                    .iter()
                    .map(|item| item.message.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            });
        let pool = if task.language == crate::verify_pool_types::CodeLanguage::Rust {
            crate::cegis_rust::expand_group(task, &top, &feedback, 4)
        } else {
            crate::cegis_bplus::expand_group(task, &top, 6)
        };
        if !pool.is_empty() {
            let pool_start = Instant::now();
            let verdicts = crate::iron_oracle::verify_task_batch(task, &pool, 4);
            if crate::neuro_agent_origin::bench_trace() {
                eprintln!(
                    "timing grpo_verify file={} pool={} ms={}",
                    task.target_file,
                    pool.len(),
                    pool_start.elapsed().as_millis()
                );
            }
            for (source, reward) in pool.into_iter().zip(verdicts) {
                if samples.iter().any(|(_, existing)| existing == &source) {
                    continue;
                }
                let dense = candidate_dense_reward(task, plan, &source, &reward);
                samples.push((dense, source));
            }
            samples.sort_by_key(|item| std::cmp::Reverse(item.0));
        }
    }
    crate::neuro_agent_elite::elite_finish(task, &mut samples);
    meta.token_count = samples.iter().map(|(_, source)| source.len()).sum();
    let group: Vec<crate::grpo::GrpoSample> = samples
        .into_iter()
        .map(|(reward_milli, source)| crate::grpo::GrpoSample {
            source,
            reward_milli,
        })
        .collect();
    let update_start = Instant::now();
    let report = crate::grpo::grpo_update(brain, tokenizer, &meta.prompt_tokens, &group, 8);
    if crate::neuro_agent_origin::bench_trace() {
        eprintln!(
            "timing grpo_update file={} group={} ops={} ms={}",
            task.target_file,
            report.group,
            report.ops,
            update_start.elapsed().as_millis()
        );
    }
    crate::neuro_agent_setup_cache::focus_observe(task, report.mean_reward_milli);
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
    meta.prompt_tokens = crate::neuro_agent_prompt::task_tokens(
        generation.task,
        &buffers.feedback_text,
        generation.vault,
        generation.tokenizer,
    );
    let cache_key = crate::neuro_agent_prefill::prepared_key(
        generation.task,
        iteration,
        &buffers.feedback_text,
        generation.vault,
    );
    if let Some(prepared) = crate::neuro_agent_prefill::take_prepared(cache_key) {
        buffers.last_backend = prepared.backend;
        meta.trace.extend(prepared.trace);
        return (
            prepared.sources,
            prepared.checked,
            prepared.repaired_before,
            prepared.repaired_inline,
        );
    }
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

fn augment_candidates(
    task: &AgentTask,
    sources: &mut Vec<crate::neuro_agent_origin::TaggedSource>,
    checked: &mut Vec<crate::verify_pool_types::Reward>,
    meta: &mut AgentMeta,
) {
    let cegis_added = crate::cegis_bplus::augment(task, sources, checked);
    if cegis_added > 0 {
        meta.trace
            .push(format!("CEGIS local_search added={cegis_added}"));
    }
    let rust_cegis = crate::cegis_rust::augment(task, sources, checked);
    if rust_cegis > 0 {
        meta.trace.push(format!("CEGIS rust added={rust_cegis}"));
    }
    meta.trace
        .push(format!("VerifyPool candidates={}", sources.len()));
}

pub fn run_react(root: &Path, task: &AgentTask, brain: &mut BrainModel) -> Result<AgentOutcome> {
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
    crate::neuro_agent_setup_cache::focus_begin(task);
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
        let rust_single = task.language == crate::verify_pool_types::CodeLanguage::Rust && iterations == 1;
        if !rust_single {
            augment_candidates(task, &mut sources, &mut checked, &mut meta);
        }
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
        let report = apply_grpo_update(
            task, &plan, &sources, &checked, brain, &tokenizer, &mut meta,
        );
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
            crate::neuro_agent_setup_cache::focus_success(task);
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
        let round = StallRound {
            sources: &sources,
            checked: &checked,
            best_source: &best_source,
        };
        if handle_stall_iteration(
            &mut stall,
            stall_key,
            iteration,
            &round,
            &mut meta,
            &mut buffers,
        ) {
            break;
        }
    }
    meta.elapsed_ms = elapsed_ms(started);
    Ok(failure_outcome(task, failure_draft(buffers), &meta))
}

struct StallRound<'a> {
    sources: &'a [crate::neuro_agent_origin::TaggedSource],
    checked: &'a [crate::verify_pool_types::Reward],
    best_source: &'a str,
}

fn handle_stall_iteration(
    stall: &mut Option<(i32, i64)>,
    stall_key: (i32, i64),
    iteration: usize,
    round: &StallRound<'_>,
    meta: &mut AgentMeta,
    buffers: &mut ReactBuffers,
) -> bool {
    let stalled = *stall == Some(stall_key);
    if stalled {
        if iteration >= 2 {
            meta.trace.push(format!(
                "EarlyStop iteration={} mean_reward={} advantage_sum={}",
                iteration.saturating_add(1),
                stall_key.0,
                stall_key.1
            ));
            return true;
        }
        crate::neuro_agent_snn::bump_exploration_scale(800);
    }
    *stall = Some(stall_key);
    let keep_going = stalled && iteration < 2;
    !keep_going
        && note_iteration_failure(
            round.sources,
            round.checked,
            iteration,
            round.best_source,
            meta,
            buffers,
        )
}
