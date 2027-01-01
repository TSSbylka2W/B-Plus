use crate::iron_oracle::verify_task_reward;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_gen::repair_source;
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource};
use crate::neuro_agent_plan::TaskPlan;
use crate::neuro_agent_semantic::semantic_gate;
use crate::verify_pool::verify_one;
use crate::verify_pool_types::{CodeLanguage, REWARD_FLOOR_MILLI, Reward, VerifyRequest};

fn penalize_stub(task: &AgentTask, plan: &TaskPlan, source: &str, reward: Reward) -> Reward {
    if reward.passed || !crate::neuro_agent_filter::stub_source(task, plan, source) {
        return reward;
    }
    let mut adjusted = reward;
    adjusted.value_milli = REWARD_FLOOR_MILLI;
    adjusted.progress_milli = 0;
    adjusted
}

fn initial_reward(task: &AgentTask, source: &str) -> Reward {
    let request = VerifyRequest::new(task.language, &task.target_file, source);
    let reward = verify_one(&request);
    if reward.passed {
        verify_task_reward(task, source)
    } else {
        reward
    }
}

fn repair_candidate(
    task: &AgentTask,
    mut reward: Reward,
    source_slot: &mut String,
) -> (Reward, bool) {
    if !reward.passed && reward.progress_milli > 0 {
        let unit_items = crate::bottom_up::verify_units(task, source_slot);
        if !unit_items.is_empty() {
            reward.diagnostics.extend(unit_items);
        }
    }
    if reward.passed {
        return (reward, false);
    }
    let repaired = repair_source(source_slot, &reward.diagnostics, &task.signature);
    let repaired = crate::neuro_agent_signature::restore(
        &repaired,
        &task.signature,
        task.language == crate::verify_pool_types::CodeLanguage::Rust,
    );
    if repaired == *source_slot {
        return (reward, false);
    }
    let request = VerifyRequest::new(task.language, &task.target_file, &repaired);
    let mut candidate = verify_one(&request);
    if candidate.passed {
        candidate = verify_task_reward(task, &repaired);
    }
    if candidate.passed || candidate.value_milli >= reward.value_milli {
        *source_slot = repaired;
        return (candidate, true);
    }
    (reward, false)
}

fn align_selected(selected: Vec<String>, original: Vec<TaggedSource>) -> Vec<TaggedSource> {
    let mut pool = original;
    let mut out = Vec::with_capacity(selected.len());
    for source in selected {
        if let Some(position) = pool.iter().position(|item| item.source == source) {
            out.push(pool.remove(position));
        } else {
            out.push(TaggedSource::new(source, SourceOrigin::Ir));
        }
    }
    out
}

pub fn repair_and_verify(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: &mut Vec<TaggedSource>,
) -> (Vec<Reward>, bool) {
    let raw: Vec<String> = sources.iter().map(|item| item.source.clone()).collect();
    let selected = crate::neuro_agent_filter::select_top(
        task,
        plan,
        raw,
        crate::neuro_agent_filter::TOP_VERIFY,
    );
    let aligned = align_selected(selected, std::mem::take(sources));
    sources.extend(aligned);
    let total = sources.len();
    let prechecked = if task.language == CodeLanguage::Rust {
        let raw_sources: Vec<String> = sources.iter().map(|item| item.source.clone()).collect();
        crate::iron_oracle::precheck_task_batch(
            task,
            &raw_sources,
            crate::verify_pool::DEFAULT_WORKERS,
        )
    } else {
        vec![Vec::new(); total]
    };
    let mut checked = Vec::with_capacity(total);
    let mut repaired_inline = false;
    for index in 0..total {
        let Some(item) = sources.get_mut(index) else {
            continue;
        };
        let reward = if task.language == CodeLanguage::BPlus {
            initial_reward(task, item.source.as_str())
        } else {
            let pre_diag = prechecked.get(index).cloned().unwrap_or_default();
            if pre_diag.is_empty() {
                let request =
                    VerifyRequest::new(task.language, &task.target_file, item.source.as_str());
                let syntax = verify_one(&request);
                if syntax.passed {
                    verify_task_reward(task, item.source.as_str())
                } else {
                    syntax
                }
            } else {
                Reward::from_diagnostics(pre_diag)
                    .with_dense(item.source.as_str(), task.language)
            }
        };
        let (reward, repaired) = repair_candidate(task, reward, &mut item.source);
        repaired_inline = repaired_inline || repaired;
        let gated = penalize_stub(task, plan, &item.source, semantic_gate(plan, &item.source, &reward));
        let baseline = task.seed_source.as_deref();
        let scored = crate::neuro_agent_opt::efficiency_reward(
            gated,
            task.optimize,
            baseline,
            &item.source,
        );
        let passed = scored.passed;
        checked.push(scored);
        if passed {
            break;
        }
    }
    sources.truncate(checked.len());
    (checked, repaired_inline)
}
