use crate::iron_oracle::verify_task_reward;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_gen::repair_source;
use crate::neuro_agent_plan::TaskPlan;
use crate::neuro_agent_semantic::semantic_gate;
use crate::verify_pool::verify_one;
use crate::verify_pool_types::{Reward, VerifyRequest};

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

pub fn repair_and_verify(
    task: &AgentTask,
    plan: &TaskPlan,
    sources: &mut Vec<String>,
) -> (Vec<Reward>, bool) {
    let selected = crate::neuro_agent_filter::select_top(
        task,
        plan,
        sources.clone(),
        crate::neuro_agent_filter::TOP_VERIFY,
    );
    sources.clear();
    sources.extend(selected);
    let total = sources.len();
    let mut checked = Vec::with_capacity(total);
    let mut repaired_inline = false;
    for index in 0..total {
        let Some(source_slot) = sources.get_mut(index) else {
            continue;
        };
        let reward = initial_reward(task, source_slot.as_str());
        let (reward, repaired) = repair_candidate(task, reward, source_slot);
        repaired_inline = repaired_inline || repaired;
        let gated = semantic_gate(plan, source_slot, &reward);
        let baseline = task.seed_source.as_deref();
        let scored = crate::neuro_agent_opt::efficiency_reward(
            gated,
            task.optimize,
            baseline,
            source_slot,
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
