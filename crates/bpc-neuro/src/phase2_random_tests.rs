use super::random_training_tasks;
use crate::neuro_agent_ir_codegen::ir_candidates;
use crate::neuro_agent_plan::plan_task;
use crate::verify_pool_types::CodeLanguage;

#[test]
fn random_tasks_expose_explicit_ir() {
    for seed in 0..16 {
        let tasks = random_training_tasks(seed, 12);
        assert_eq!(tasks.len(), 12);
        for task in &tasks {
            let plan = plan_task(task, "");
            assert!(plan.ir.explicit_rules > 0, "seed {seed} {}", task.signature);
            let candidates = ir_candidates(task, &plan);
            assert_eq!(candidates.len(), 1, "seed {seed} {}", task.signature);
        }
        let rust = tasks
            .iter()
            .filter(|task| task.language == CodeLanguage::Rust)
            .count();
        let bplus = tasks
            .iter()
            .filter(|task| task.language == CodeLanguage::BPlus)
            .count();
        assert!(rust > 0 && bplus > 0, "seed {seed}");
    }
}

#[test]
fn random_rust_tasks_pass_generated_tests() {
    let tasks = random_training_tasks(11, 6);
    for task in tasks
        .iter()
        .filter(|task| task.language == CodeLanguage::Rust)
        .take(2)
    {
        let plan = plan_task(task, "");
        let candidates = ir_candidates(task, &plan);
        assert!(
            !candidates.is_empty(),
            "no candidate for {}",
            task.signature
        );
        if let Some(source) = candidates.first() {
            let reward = crate::iron_oracle::verify_task_reward(task, source);
            assert!(
                reward.passed,
                "{} failed: {:?}",
                task.signature, reward.diagnostics
            );
        }
    }
}
