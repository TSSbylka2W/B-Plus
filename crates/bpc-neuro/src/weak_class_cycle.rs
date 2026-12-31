use crate::brain_model::BrainModel;
use crate::neuro_agent::AgentTask;
use crate::phase2_types::Phase2Config;
use crate::{NeuroError, Result};
use std::path::Path;

pub const WEAK_CLASS_TRAINING_TASKS: usize = 32;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WeakClass {
    pub name: String,
    pub nn_solved: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WeakCycleReport {
    pub rounds: usize,
    pub weak_classes: Vec<String>,
    pub training_tasks: usize,
    pub passed: usize,
    pub stdp_updates: usize,
    pub saved_weights: String,
}

pub fn failed_classes(outcomes: &[WeakClass]) -> Vec<String> {
    outcomes
        .iter()
        .filter(|item| item.total > 0 && item.nn_solved == 0)
        .map(|item| item.name.clone())
        .collect()
}

fn class_kind(name: &str) -> u8 {
    let lower = name.to_lowercase();
    if ["lifetime", "parser", "zero_copy", "borrow", "slice", "scan"]
        .iter()
        .any(|token| lower.contains(token))
    {
        0
    } else if ["atomic", "ring", "spsc", "lock", "thread"]
        .iter()
        .any(|token| lower.contains(token))
    {
        1
    } else if ["stream", "decoder", "chunk"]
        .iter()
        .any(|token| lower.contains(token))
    {
        2
    } else {
        3
    }
}

fn matches_kind(task: &AgentTask, kind: u8) -> bool {
    let spec = task.task.as_deref().unwrap_or("");
    match kind {
        0 => task.signature.contains("<'a>") && task.signature.contains("&'a [u8]"),
        1 => spec.contains("AtomicUsize"),
        2 => task.signature.contains("chunks: &[&[u8]]"),
        _ => true,
    }
}

pub fn training_tasks_for(class: &str, seed: u64, count: usize) -> Vec<AgentTask> {
    if count == 0 {
        return Vec::new();
    }
    let kind = class_kind(class);
    if kind == 3 {
        let mut out = crate::curriculum::class_curriculum_tasks(class, seed, count);
        if out.len() < count {
            out.extend(crate::phase2_random::random_training_tasks(
                seed ^ 0x51ED_270B,
                count.saturating_sub(out.len()),
            ));
        }
        return out;
    }
    let pool = crate::phase2_primitives::primitive_training_tasks(
        seed,
        count.saturating_mul(6).max(18),
    );
    let mut tasks: Vec<AgentTask> = pool
        .into_iter()
        .filter(|task| matches_kind(task, kind))
        .take(count)
        .collect();
    if tasks.len() < count {
        tasks.extend(crate::phase2_random::random_training_tasks(
            seed ^ 0x51ED_270B,
            count.saturating_sub(tasks.len()),
        ));
    }
    tasks
}

pub fn train_weak_classes(
    root: &Path,
    sandbox: &Path,
    config: &Phase2Config,
    classes: &[String],
    seed: u64,
) -> Result<WeakCycleReport> {
    train_weak_classes_with(root, sandbox, config, classes, seed, WEAK_CLASS_TRAINING_TASKS)
}

pub fn train_weak_classes_with(
    root: &Path,
    sandbox: &Path,
    config: &Phase2Config,
    classes: &[String],
    seed: u64,
    per_class: usize,
) -> Result<WeakCycleReport> {
    let mut tasks = Vec::new();
    for (index, class) in classes.iter().enumerate() {
        let class_seed = seed ^ u64::try_from(index).unwrap_or(0).wrapping_mul(0x9E37);
        tasks.extend(training_tasks_for(
            class,
            class_seed,
            per_class.max(1),
        ));
    }
    let mut report = WeakCycleReport {
        weak_classes: classes.to_vec(),
        training_tasks: tasks.len(),
        ..WeakCycleReport::default()
    };
    if tasks.is_empty() {
        return Ok(report);
    }
    let mut train_config = *config;
    train_config.max_tasks = train_config.max_tasks.max(tasks.len());
    train_config.formula_seeds = 0;
    let mut brain = BrainModel::load_for_root(root)?;
    if crate::golden::load_golden(root).is_err() {
        crate::golden::save_golden(root, &brain)?;
    }
    let results = crate::phase2::run_phase2_tasks(sandbox, &train_config, &mut brain, &tasks)?;
    report.passed = results.iter().filter(|item| item.success).count();
    report.stdp_updates = results.iter().map(|item| item.stdp_updates).sum();
    report.saved_weights = brain.save_for_root(root)?;
    Ok(report)
}

pub fn per_class_budget(total_tasks: usize, class_count: usize) -> usize {
    (total_tasks / class_count.max(1)).max(1)
}

fn run_cycle_impl<F>(
    root: &Path,
    sandbox: &Path,
    config: &Phase2Config,
    seed: u64,
    max_rounds: usize,
    budget: Option<usize>,
    mut exam: F,
) -> Result<WeakCycleReport>
where
    F: FnMut(&Path) -> Vec<WeakClass>,
{
    if max_rounds == 0 {
        return Ok(WeakCycleReport::default());
    }
    std::fs::create_dir_all(sandbox)
        .map_err(|error| NeuroError::Io(format!("cannot create sandbox: {error}")))?;
    let mut total = WeakCycleReport::default();
    for round in 0..max_rounds {
        let weak = failed_classes(&exam(root));
        if weak.is_empty() {
            break;
        }
        let per_class = budget
            .map_or(WEAK_CLASS_TRAINING_TASKS, |value| per_class_budget(value, weak.len()));
        let round_seed = seed.wrapping_add(u64::try_from(round).unwrap_or(0).wrapping_mul(0x9E37));
        let report = train_weak_classes_with(
            root,
            sandbox,
            config,
            &weak,
            round_seed,
            per_class,
        )?;
        total.rounds = total.rounds.saturating_add(1);
        total.weak_classes.extend(report.weak_classes);
        total.training_tasks = total.training_tasks.saturating_add(report.training_tasks);
        total.passed = total.passed.saturating_add(report.passed);
        total.stdp_updates = total.stdp_updates.saturating_add(report.stdp_updates);
        total.saved_weights = report.saved_weights;
    }
    Ok(total)
}

pub fn run_automatic_cycle<F>(
    root: &Path,
    sandbox: &Path,
    config: &Phase2Config,
    seed: u64,
    max_rounds: usize,
    exam: F,
) -> Result<WeakCycleReport>
where
    F: FnMut(&Path) -> Vec<WeakClass>,
{
    run_cycle_impl(root, sandbox, config, seed, max_rounds, None, exam)
}

pub fn run_automatic_cycle_budget<F>(
    root: &Path,
    sandbox: &Path,
    config: &Phase2Config,
    seed: u64,
    max_rounds: usize,
    total_tasks: usize,
    exam: F,
) -> Result<WeakCycleReport>
where
    F: FnMut(&Path) -> Vec<WeakClass>,
{
    run_cycle_impl(
        root,
        sandbox,
        config,
        seed,
        max_rounds,
        Some(total_tasks.max(1)),
        exam,
    )
}

#[cfg(test)]
#[path = "weak_class_cycle_tests.rs"]
mod tests;
