use bpc_neuro::brain_model::{BrainModel, shared_brain_path};
use bpc_neuro::neuro_agent::{
    AgentOutcome, AgentTask, run_agent_task, run_agent_task_on_brain,
};
use bpc_neuro::Result;
use std::path::Path;
use std::sync::OnceLock;

fn baseline_brain() -> Option<BrainModel> {
    static CACHE: OnceLock<Option<BrainModel>> = OnceLock::new();
    CACHE
        .get_or_init(|| BrainModel::load_path(&shared_brain_path()).ok())
        .clone()
}

pub fn run_benchmark_task(root: &Path, task: &AgentTask) -> Result<AgentOutcome> {
    baseline_brain().map_or_else(
        || run_agent_task(root, task),
        |mut brain| run_agent_task_on_brain(root, task, &mut brain),
    )
}
