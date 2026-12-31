use crate::iron_oracle::verify_task_batch;
use crate::neuro_agent::{AgentTask, QualityPolicy};
use crate::phase2_evolve_seeds::{FormulaSeed, boundary_test_module};
use crate::verify_pool_types::CodeLanguage;
use crate::verify_rust_quality::{AsmMetrics, lint_asm, source_asm_metrics};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FormulaCandidateScore {
    pub passed: bool,
    pub improved: bool,
    pub reward_milli: i32,
    pub progress_milli: i32,
    pub instructions: usize,
}

fn formula_task(seed: &FormulaSeed) -> AgentTask {
    let target = format!("src/phase2/formula/{}.rs", seed.name);
    let test = boundary_test_module(seed);
    AgentTask::new(CodeLanguage::Rust, &target, seed.signature).with_test(&test)
}

pub fn baseline_asm(seed: &FormulaSeed) -> Option<AsmMetrics> {
    source_asm_metrics(seed.source, seed.name)
}

fn candidate_improvement(
    seed: &FormulaSeed,
    candidate: &str,
    base: &AsmMetrics,
) -> Option<AsmMetrics> {
    let metrics = source_asm_metrics(candidate, seed.name)?;
    let limit = u32::try_from(base.instructions).unwrap_or(u32::MAX);
    let policy = QualityPolicy::no_alloc().with_max_instructions(limit);
    if !lint_asm(policy, &metrics, candidate.len()).is_empty() {
        return None;
    }
    let shorter = candidate.len() < seed.source.len();
    let fewer = metrics.instructions < base.instructions;
    let cheaper = crate::neuro_agent_opt::estimate_cost(candidate)
        < crate::neuro_agent_opt::estimate_cost(seed.source);
    (shorter || fewer || cheaper).then_some(metrics)
}

pub fn verify_seed_candidates(
    seed: &FormulaSeed,
    candidates: &[String],
    workers: usize,
) -> Vec<FormulaCandidateScore> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let task = formula_task(seed);
    let rewards = verify_task_batch(&task, candidates, workers.clamp(1, 8));
    let base = if rewards.iter().any(|reward| reward.passed) {
        baseline_asm(seed)
    } else {
        None
    };
    candidates
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let Some(reward) = rewards.get(index) else {
                return FormulaCandidateScore::default();
            };
            let passed = reward.passed;
            let metrics = if passed {
                base.and_then(|value| candidate_improvement(seed, source, &value))
            } else {
                None
            };
            FormulaCandidateScore {
                passed,
                improved: metrics.is_some(),
                reward_milli: reward.value_milli,
                progress_milli: reward.progress_milli,
                instructions: metrics.map_or(0, |value| value.instructions),
            }
        })
        .collect()
}
