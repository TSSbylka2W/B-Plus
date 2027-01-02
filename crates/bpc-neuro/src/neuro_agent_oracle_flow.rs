use crate::iron_oracle::verify_task_reward;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_gen::repair_source;
use crate::neuro_agent_origin::{SourceOrigin, TaggedSource};
use crate::neuro_agent_plan::TaskPlan;
use crate::neuro_agent_semantic::semantic_gate;
use crate::verify_pool::verify_one;
use crate::verify_pool_types::{
    CodeLanguage, REWARD_FLOOR_MILLI, REWARD_SUCCESS_MILLI, Reward, VerifyDiagnostic, VerifyRequest,
};
use rayon::prelude::*;

const RUST_TOP_VERIFY: usize = 2;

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

fn demote_unverified(reward: &mut Reward) {
    if reward.passed {
        reward.passed = false;
        reward.value_milli = REWARD_SUCCESS_MILLI.saturating_sub(1);
    }
}

fn repair_candidate(
    task: &AgentTask,
    mut reward: Reward,
    source_slot: &mut String,
    syntax_only: bool,
) -> (Reward, bool) {
    if !syntax_only && !reward.passed && reward.progress_milli > 0 {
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
    if syntax_only {
        demote_unverified(&mut candidate);
    } else if candidate.passed {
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

fn evaluate_source(
    task: &AgentTask,
    plan: &TaskPlan,
    source: String,
    pre_diag: Vec<VerifyDiagnostic>,
    syntax_only: bool,
) -> (String, Reward, bool) {
    let mut source_slot = source;
    let reward = if task.language == CodeLanguage::BPlus {
        initial_reward(task, source_slot.as_str())
    } else if pre_diag.is_empty() {
        verify_task_reward(task, source_slot.as_str())
    } else {
        Reward::from_diagnostics(pre_diag).with_dense(source_slot.as_str(), task.language)
    };
    let (reward, repaired) = repair_candidate(task, reward, &mut source_slot, syntax_only);
    let gated = penalize_stub(
        task,
        plan,
        source_slot.as_str(),
        semantic_gate(plan, source_slot.as_str(), &reward),
    );
    let baseline = task.seed_source.as_deref();
    let scored = crate::neuro_agent_opt::efficiency_reward(
        gated,
        task.optimize,
        baseline,
        source_slot.as_str(),
    );
    (source_slot, scored, repaired)
}

pub fn repair_and_verify(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: &mut Vec<TaggedSource>,
) -> (Vec<Reward>, bool) {
    repair_and_verify_with(task, plan, sources, false)
}

pub fn prepare_repair_and_verify(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: &mut Vec<TaggedSource>,
) -> (Vec<Reward>, bool) {
    repair_and_verify_with(task, plan, sources, task.language == CodeLanguage::Rust)
}

fn repair_and_verify_with(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: &mut Vec<TaggedSource>,
    syntax_only: bool,
) -> (Vec<Reward>, bool) {
    let raw: Vec<String> = sources.iter().map(|item| item.source.clone()).collect();
    let limit = if task.language == CodeLanguage::Rust {
        RUST_TOP_VERIFY
    } else {
        crate::neuro_agent_filter::TOP_VERIFY
    };
    let selected = crate::neuro_agent_filter::select_top(task, plan, raw, limit);
    let aligned = align_selected(selected, std::mem::take(sources));
    sources.extend(aligned);
    let total = sources.len();
    let evaluated: Vec<(String, Reward, bool)> = (0..total)
        .into_par_iter()
        .map(|index| {
            let source = sources
                .get(index)
                .map_or_default(|item| item.source.clone());
            evaluate_source(task, plan, source, Vec::new(), syntax_only)
        })
        .collect();
    let mut checked = Vec::with_capacity(total);
    let mut repaired_inline = false;
    for (index, (source, scored, repaired)) in evaluated.into_iter().enumerate() {
        repaired_inline = repaired_inline || repaired;
        let passed = scored.passed;
        if let Some(item) = sources.get_mut(index) {
            item.source = source;
        }
        checked.push(scored);
        if passed {
            break;
        }
    }
    sources.truncate(checked.len());
    (checked, repaired_inline)
}
