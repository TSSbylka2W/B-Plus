use crate::brain_model::BrainModel;
use crate::curriculum_frontier::{
    FRONTIER_MUTATIONS, FRONTIER_PASS_TARGET_MILLI, FRONTIER_ROUNDS, frontier_variants,
    full_task, pass_rate_milli,
};
use crate::neuro_agent::AgentTask;
use crate::phase2_types::Phase2Config;
use crate::weak_class_cycle::{WeakCycleReport, training_tasks_for};
use crate::Result;
use std::path::Path;

fn run_batch(
    report: &mut WeakCycleReport,
    sandbox: &Path,
    config: &Phase2Config,
    brain: &mut BrainModel,
    tasks: &[AgentTask],
) -> Result<usize> {
    if tasks.is_empty() {
        return Ok(0);
    }
    let mut batch_config = *config;
    batch_config.max_tasks = tasks.len().max(1);
    let results = crate::phase2::run_phase2_tasks(sandbox, &batch_config, brain, tasks)?;
    let passed = results.iter().filter(|item| item.success).count();
    report.training_tasks = report.training_tasks.saturating_add(results.len());
    report.passed = report.passed.saturating_add(passed);
    report.stdp_updates = report
        .stdp_updates
        .saturating_add(results.iter().map(|item| item.stdp_updates).sum::<usize>());
    Ok(passed)
}

fn train_frontier_class(
    report: &mut WeakCycleReport,
    sandbox: &Path,
    config: &Phase2Config,
    brain: &mut BrainModel,
    class: &str,
    seed: u64,
) -> Result<()> {
    for round in 0..FRONTIER_ROUNDS {
        let round_seed = seed.wrapping_add(
            u64::try_from(round)
                .unwrap_or(0)
                .wrapping_mul(0x517c_c1b7_2722_0a95),
        );
        let variants = frontier_variants(class, round_seed, FRONTIER_MUTATIONS);
        let passed = run_batch(report, sandbox, config, brain, &variants)?;
        let rate = pass_rate_milli(passed, variants.len());
        if rate >= FRONTIER_PASS_TARGET_MILLI {
            if let Some(full) = full_task(class, round_seed, config.batch, config.iterations) {
                let _ = run_batch(report, sandbox, config, brain, &[full])?;
            }
            break;
        }
    }
    Ok(())
}

pub fn train_mixed(
    root: &Path,
    sandbox: &Path,
    config: &Phase2Config,
    classes: &[String],
    frontier: &[String],
    seed: u64,
    per_class: usize,
) -> Result<WeakCycleReport> {
    let mut regular = Vec::new();
    let mut frontier_names = Vec::new();
    for (index, class) in classes.iter().enumerate() {
        let class_seed = seed ^ u64::try_from(index).unwrap_or(0).wrapping_mul(0x9E37);
        if frontier.iter().any(|name| name == class) {
            frontier_names.push((class.clone(), class_seed));
        } else {
            regular.extend(training_tasks_for(class, class_seed, per_class.max(1)));
        }
    }
    let mut report = WeakCycleReport {
        weak_classes: classes.to_vec(),
        ..WeakCycleReport::default()
    };
    if regular.is_empty() && frontier_names.is_empty() {
        return Ok(report);
    }
    let mut train_config = *config;
    train_config.formula_seeds = 0;
    let mut brain = BrainModel::load_for_root(root)?;
    if crate::golden::load_golden(root).is_err() {
        crate::golden::save_golden(root, &brain)?;
    }
    if !regular.is_empty() {
        let _ = run_batch(&mut report, sandbox, &train_config, &mut brain, &regular)?;
    }
    for (class, class_seed) in frontier_names {
        train_frontier_class(
            &mut report,
            sandbox,
            &train_config,
            &mut brain,
            &class,
            class_seed,
        )?;
    }
    report.saved_weights = brain.save_for_root(root)?;
    Ok(report)
}
