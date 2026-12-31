pub use crate::phase2_types::{Phase2Config, Phase2Report, Phase2TaskResult};
use crate::brain_model::BrainModel;
use crate::neuro_agent::{AgentTask, run_agent_task_on_brain};
use crate::phase2_tasks::phase2_tasks;
use crate::verify_pool::CodeLanguage;
use crate::{NeuroError, Result};
use std::fs;
use std::path::Path;
use std::time::Instant;

fn normalize_task(task: &AgentTask, config: &Phase2Config) -> AgentTask {
    let mut next = task.clone();
    next.batch = config.batch;
    next.iterations = config.iterations;
    if config.clippy && next.language == CodeLanguage::Rust {
        next.cargo_check = true;
    }
    next
}

fn failed_result(index: usize, task: &AgentTask, message: String) -> Phase2TaskResult {
    Phase2TaskResult {
        index,
        name: task.target_file.clone(),
        language: task.language,
        success: false,
        iterations: 0,
        best_reward_milli: -4000,
        stdp_updates: 0,
        backend: "unavailable".to_owned(),
        clippy_checked: false,
        clippy_passed: false,
        diagnostics: message,
    }
}

pub fn run_phase2_tasks(
    sandbox: &Path,
    config: &Phase2Config,
    brain: &mut BrainModel,
    tasks: &[AgentTask],
) -> Result<Vec<Phase2TaskResult>> {
    config.validate()?;
    fs::create_dir_all(sandbox)
        .map_err(|error| NeuroError::Io(format!("cannot create sandbox: {error}")))?;
    let mut results = Vec::new();
    for (index, base) in tasks.iter().take(config.max_tasks).enumerate() {
        let task = normalize_task(base, config);
        let clippy_checked = config.clippy && task.language == CodeLanguage::Rust;
        let outcome = match run_agent_task_on_brain(sandbox, &task, brain) {
            Ok(outcome) => outcome,
            Err(error) => {
                results.push(failed_result(index, &task, error.to_string()));
                continue;
            }
        };
        results.push(Phase2TaskResult {
            index,
            name: task.target_file.clone(),
            language: task.language,
            success: outcome.success,
            iterations: outcome.iterations,
            best_reward_milli: outcome.best_reward_milli,
            stdp_updates: outcome.stdp_updates,
            backend: outcome.backend,
            clippy_checked,
            clippy_passed: clippy_checked && outcome.success,
            diagnostics: outcome.diagnostics,
        });
    }
    Ok(results)
}

fn summarize(
    results: Vec<Phase2TaskResult>,
    saved_weights: String,
    elapsed_ms: u128,
) -> Phase2Report {
    let mut report = Phase2Report {
        saved_weights,
        elapsed_ms,
        ..Phase2Report::default()
    };
    for item in &results {
        report.tasks = report.tasks.saturating_add(1);
        if item.language == CodeLanguage::Rust {
            report.rust_tasks = report.rust_tasks.saturating_add(1);
        } else {
            report.bplus_tasks = report.bplus_tasks.saturating_add(1);
        }
        if item.success {
            report.passed = report.passed.saturating_add(1);
        } else {
            report.failed = report.failed.saturating_add(1);
        }
        if item.clippy_checked {
            report.clippy_checked = report.clippy_checked.saturating_add(1);
        }
        if item.clippy_passed {
            report.clippy_passed = report.clippy_passed.saturating_add(1);
        }
        report.stdp_updates = report.stdp_updates.saturating_add(item.stdp_updates);
        report.total_iterations = report.total_iterations.saturating_add(item.iterations);
        if report.backend.is_empty() || (item.backend == "gpu-wgpu" && item.success) {
            report.backend.clone_from(&item.backend);
        }
    }
    report.results = results;
    report
}

pub fn run_phase2_with_tasks(
    root: &Path,
    sandbox: &Path,
    config: &Phase2Config,
    tasks: &[AgentTask],
) -> Result<Phase2Report> {
    config.validate()?;
    let started = Instant::now();
    let mut brain = BrainModel::load_for_root(root)?;
    let results = run_phase2_tasks(sandbox, config, &mut brain, tasks)?;
    let mut report = summarize(results, String::new(), 0);
    if config.formula_seeds > 0 {
        let formula = crate::phase2_evolve::run_formula_search(root, config, &mut brain)?;
        report.formula_seeds = formula.seeds;
        report.formula_variants = formula.variants;
        report.formula_verified = formula.verified;
        report.formula_improved = formula.improved;
        report.formula_saved = formula.saved;
        report.formula_best_reward_milli = formula.best_reward_milli;
        report.formula_stdp_updates = formula.stdp_updates;
        report.formula_backend = formula.backend;
        report.stdp_updates = report.stdp_updates.saturating_add(formula.stdp_updates);
    }
    report.saved_weights = brain.save_for_root(root)?;
    report.elapsed_ms = started.elapsed().as_millis();
    Ok(report)
}

pub fn run_phase2(root: &Path, config: &Phase2Config) -> Result<Phase2Report> {
    let sandbox = root
        .join(".bpc")
        .join("neuro_sandbox")
        .join("phase2");
    let _ = fs::remove_dir_all(&sandbox);
    let tasks = phase2_tasks();
    run_phase2_with_tasks(root, &sandbox, config, &tasks)
}

#[cfg(test)]
mod tests {
    use super::{Phase2Config, run_phase2_tasks};
    use crate::brain_model::{BrainModel, BrainShape};
    use crate::neuro_agent::AgentTask;
    use crate::verify_pool::CodeLanguage;

    #[test]
    fn phase2_runs_sandbox_tasks_and_updates_weights() {
        let root = std::env::temp_dir().join(format!("bpc-phase2-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let shape = BrainShape::new(16, 1).expect("shape");
        let mut brain = BrainModel::new(shape).expect("brain");
        let tasks = vec![
            AgentTask::new(
                CodeLanguage::BPlus,
                "src/phase2/bplus_add_pair.bplus",
                "fn add_pair(first_value: i64, second_value: i64) -> i64",
            ),
            AgentTask::new(
                CodeLanguage::Rust,
                "src/phase2/rust_add_pair.rs",
                "pub fn add_pair(first_value: i64, second_value: i64) -> i64",
            ),
        ];
        let config = Phase2Config {
            batch: 4,
            iterations: 2,
            max_tasks: 4,
            clippy: false,
            formula_batch: 0,
            formula_seeds: 0,
        };
        let results = run_phase2_tasks(&root, &config, &mut brain, &tasks).expect("phase2");
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|item| item.success), "{results:?}");
        assert!(results.iter().any(|item| item.stdp_updates > 0));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn phase2_verifies_procedural_tasks_in_both_languages() {
        let root = std::env::temp_dir().join(format!("bpc-phase2-proc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let shape = BrainShape::new(16, 1).expect("shape");
        let mut brain = BrainModel::new(shape).expect("brain");
        let wanted = [
            "pack_byte_pair",
            "step_lamp_machine",
            "sat_shift_bounded",
            "mod_mul_wrap",
        ];
        let tasks: Vec<AgentTask> = crate::phase2_tasks::phase2_tasks()
            .into_iter()
            .filter(|task| {
                task.task.is_some() && wanted.iter().any(|name| task.signature.contains(name))
            })
            .collect();
        assert_eq!(tasks.len(), 8);
        let config = Phase2Config {
            batch: 2,
            iterations: 1,
            max_tasks: 8,
            clippy: false,
            formula_batch: 0,
            formula_seeds: 0,
        };
        let results = run_phase2_tasks(&root, &config, &mut brain, &tasks).expect("phase2");
        assert_eq!(results.len(), 8);
        assert!(results.iter().all(|item| item.success), "{results:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
