use crate::brain_model::BrainModel;
use crate::hard_exam::{ExamConfig, nn_total, run_exam};
use crate::phase2_types::Phase2Config;
use crate::weak_class_cycle::{WeakClass, failed_classes, run_automatic_cycle_budget};
use crate::{NeuroError, Result};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct AutoTrainConfig {
    pub rounds: usize,
    pub tasks_per_round: usize,
    pub batch: usize,
    pub iterations: usize,
    pub samples: usize,
    pub exam_batch: usize,
    pub exam_iterations: usize,
    pub seed: u64,
    pub clippy: bool,
}

impl Default for AutoTrainConfig {
    fn default() -> Self {
        Self {
            rounds: 1,
            tasks_per_round: 128,
            batch: 256,
            iterations: 4,
            samples: 1,
            exam_batch: 16,
            exam_iterations: 2,
            seed: 0x0011_5eed_1234_abcd,
            clippy: false,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AutoTrainReport {
    pub rounds: usize,
    pub weak_classes: Vec<String>,
    pub training_tasks: usize,
    pub passed: usize,
    pub stdp_updates: usize,
    pub saved_weights: String,
    pub rollbacks: usize,
    pub golden_updates: usize,
    pub before_nn: usize,
    pub after_nn: usize,
    pub exam_before: Vec<WeakClass>,
    pub exam_after: Vec<WeakClass>,
}

pub fn should_update_golden(before_nn: usize, after_nn: usize) -> bool {
    after_nn > before_nn
}

fn phase2_config(config: &AutoTrainConfig) -> Phase2Config {
    Phase2Config {
        batch: config.batch.max(1),
        iterations: config.iterations.clamp(1, 8),
        max_tasks: config.tasks_per_round.max(1),
        clippy: config.clippy,
        formula_seeds: 0,
        ..Phase2Config::default()
    }
}

fn ensure_golden(root: &Path) -> Result<()> {
    if crate::golden::load_golden(root).is_ok() {
        return Ok(());
    }
    let brain = BrainModel::load_for_root(root)?;
    crate::golden::save_golden(root, &brain)?;
    Ok(())
}

fn restore_golden(root: &Path) -> Result<()> {
    let brain = crate::golden::load_golden(root)?;
    let _ = brain.save_for_root(root)?;
    Ok(())
}

fn round_seed(base: u64, round: usize) -> u64 {
    base.wrapping_add(
        u64::try_from(round)
            .unwrap_or(0)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15),
    )
}

fn accumulate(report: &mut AutoTrainReport, round: &crate::weak_class_cycle::WeakCycleReport) {
    report.rounds = report.rounds.saturating_add(round.rounds);
    report.weak_classes.extend(round.weak_classes.clone());
    report.training_tasks = report.training_tasks.saturating_add(round.training_tasks);
    report.passed = report.passed.saturating_add(round.passed);
    report.stdp_updates = report.stdp_updates.saturating_add(round.stdp_updates);
    if !round.saved_weights.is_empty() {
        report.saved_weights.clone_from(&round.saved_weights);
    }
}

pub fn run_auto_train_with<F>(
    root: &Path,
    config: &AutoTrainConfig,
    mut exam: F,
) -> Result<AutoTrainReport>
where
    F: FnMut(&Path) -> Vec<WeakClass>,
{
    let mut report = AutoTrainReport {
        exam_before: exam(root),
        ..AutoTrainReport::default()
    };
    if config.rounds == 0 || failed_classes(&report.exam_before).is_empty() {
        report.exam_after.clone_from(&report.exam_before);
        report.before_nn = nn_total(&report.exam_before);
        report.after_nn = report.before_nn;
        return Ok(report);
    }
    ensure_golden(root)?;
    let sandbox = crate::safety_guard::create_sandbox("auto-train").map_err(NeuroError::Io)?;
    let _ = std::fs::remove_dir_all(&sandbox);
    std::fs::create_dir_all(&sandbox)
        .map_err(|error| NeuroError::Io(format!("cannot create auto-train sandbox: {error}")))?;
    let phase_config = phase2_config(config);
    let mut current = report.exam_before.clone();
    for round in 0..config.rounds {
        if failed_classes(&current).is_empty() {
            break;
        }
        let before_nn = nn_total(&current);
        let snapshot = current.clone();
        let seed = round_seed(config.seed, round);
        let result = run_automatic_cycle_budget(
            root,
            &sandbox,
            &phase_config,
            seed,
            1,
            config.tasks_per_round.max(1),
            |_| snapshot.clone(),
        );
        match result {
            Ok(cycle) => accumulate(&mut report, &cycle),
            Err(error) => {
                let _ = crate::safety_guard::safe_remove_dir_all(&sandbox);
                let _ = restore_golden(root);
                return Err(error);
            }
        }
        let after = exam(root);
        let after_nn = nn_total(&after);
        if should_update_golden(before_nn, after_nn) {
            let trained = BrainModel::load_for_root(root)?;
            crate::golden::save_golden(root, &trained)?;
            report.golden_updates = report.golden_updates.saturating_add(1);
        } else {
            restore_golden(root)?;
            report.rollbacks = report.rollbacks.saturating_add(1);
        }
        report.exam_after.clone_from(&after);
        current = after;
    }
    let _ = crate::safety_guard::safe_remove_dir_all(&sandbox);
    report.before_nn = nn_total(&report.exam_before);
    report.after_nn = nn_total(&report.exam_after);
    Ok(report)
}

pub fn run_auto_train(root: &Path, config: &AutoTrainConfig) -> Result<AutoTrainReport> {
    let exam_config = ExamConfig {
        samples: config.samples.max(1),
        batch: config.exam_batch.max(1),
        iterations: config.exam_iterations.clamp(1, 8),
        seed: config.seed,
    };
    run_auto_train_with(root, config, |root| run_exam(root, &exam_config))
}

#[cfg(test)]
#[path = "auto_train_tests.rs"]
mod tests;
