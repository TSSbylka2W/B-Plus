use crate::neuro_agent::{AgentMeta, AgentTask};
use crate::neuro_agent_plan::{TaskPlan, plan_task, vault_query_for};
use crate::neuro_agent_react_state::elapsed_ms;
use crate::neuro_agent_react_util::one_line;
use crate::vault_bridge::vault_slice_for;
use std::path::Path;
use std::time::Instant;

pub fn query_and_plan(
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
    meta.trace
        .push(format!("Plan {}", one_line(&meta.plan.join(" | "), 420)));
    (slice, plan)
}

pub fn apply_optimization_meta(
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
    meta.optimization_formulas
        .clone_from(&plan.optimization_formulas);
    if !applied.is_empty() {
        meta.trace.push(format!(
            "Optimize applied={} cost={}->{}",
            applied.join(","),
            meta.baseline_cost,
            meta.optimized_cost
        ));
    }
}
