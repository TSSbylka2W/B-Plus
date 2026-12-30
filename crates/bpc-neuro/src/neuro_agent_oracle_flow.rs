use crate::iron_oracle::{verify_task_batch, verify_task_reward};
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_gen::repair_source;
use crate::neuro_agent_plan::TaskPlan;
use crate::neuro_agent_semantic::semantic_gate;
use crate::verify_pool::{default_workers, verify_batch, verify_one};
use crate::verify_pool_types::{Reward, VerifyRequest};

fn apply_iron_oracle(task: &AgentTask, sources: &[String], mut rewards: Vec<Reward>) -> Vec<Reward> {
    let mut indices = Vec::new();
    let mut candidates = Vec::new();
    for (index, reward) in rewards.iter().enumerate() {
        if reward.passed && let Some(source) = sources.get(index) {
            indices.push(index);
            candidates.push(source.clone());
        }
    }
    let oracle = verify_task_batch(task, &candidates, default_workers());
    for (slot, index) in indices.into_iter().enumerate() {
        let Some(oracle_reward) = oracle.get(slot) else {
            continue;
        };
        if !oracle_reward.passed && let Some(target) = rewards.get_mut(index) {
            *target = oracle_reward.clone();
        }
    }
    rewards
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
    let requests: Vec<VerifyRequest> = sources
        .iter()
        .map(|source| VerifyRequest::new(task.language, &task.target_file, source))
        .collect();
    let rewards = apply_iron_oracle(
        task,
        sources,
        verify_batch(&requests, default_workers()),
    );
    let mut checked = Vec::with_capacity(sources.len());
    let mut repaired_inline = false;
    for (index, mut reward) in rewards.into_iter().enumerate() {
        let Some(source_slot) = sources.get_mut(index) else {
            continue;
        };
        if !reward.passed && reward.progress_milli > 0 {
            let unit_items = crate::bottom_up::verify_units(task, source_slot);
            if !unit_items.is_empty() {
                reward.diagnostics.extend(unit_items);
            }
        }
        if !reward.passed {
            let repaired = repair_source(source_slot, &reward.diagnostics, &task.signature);
            if repaired != *source_slot {
                let request = VerifyRequest::new(task.language, &task.target_file, &repaired);
                let mut candidate = verify_one(&request);
                if candidate.passed {
                    candidate = verify_task_reward(task, &repaired);
                }
                if candidate.passed || candidate.value_milli >= reward.value_milli {
                    *source_slot = repaired;
                    reward = candidate;
                    repaired_inline = true;
                }
            }
        }
        let gated = semantic_gate(plan, source_slot, &reward);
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
