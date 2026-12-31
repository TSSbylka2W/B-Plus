use crate::instance_mortality::MortalityTracker;
use crate::live::LiveReport;
use crate::proactive_care::CareSignals;
use crate::senses::{SensoryEvent, SensoryKind};
use crate::watchdog::ThermalSample;
use crate::workspace::{GlobalWorkspace, WorkspaceReport};
use std::path::Path;

fn is_work_event(event: &SensoryEvent) -> bool {
    matches!(
        event.kind,
        SensoryKind::FileCreated
            | SensoryKind::FileModified
            | SensoryKind::FileRemoved
            | SensoryKind::Build
    )
}

pub fn observe_care(
    workspace: &mut GlobalWorkspace,
    cognitive: &mut WorkspaceReport,
    events: &[SensoryEvent],
    sample: &ThermalSample,
    paused: usize,
    report: &mut LiveReport,
) {
    if events.is_empty() {
        report.proactive_idle_streak = report.proactive_idle_streak.saturating_add(1);
    } else {
        report.proactive_idle_streak = 0;
    }
    let file_changes = events.iter().filter(|event| is_work_event(event)).count();
    let compiler_errors = events
        .iter()
        .filter(|event| event.kind == SensoryKind::CompilerError)
        .count();
    let signals = CareSignals {
        file_changes,
        cpu_load_percent: sample.cpu_load_percent,
        thermal_pause: paused > 0,
        effort: cognitive.neuromod.effort_charge(),
        frustration: cognitive.neuromod.frustration,
        compiler_errors,
        idle_cycles: report.proactive_idle_streak,
        resource_stress: cognitive.resource.stress,
        goal_ready: !report.last_goal.is_empty(),
    };
    if let Some(care) = workspace.proactive_care(signals) {
        report.proactive_care_actions = report.proactive_care_actions.saturating_add(1);
        report.last_care_target.clone_from(&care.target);
        if cognitive.initiative.is_none() {
            cognitive.initiative = Some(care);
        }
    }
}

pub fn observe_consciousness(
    workspace: &GlobalWorkspace,
    cognitive: &WorkspaceReport,
    tracker: &mut MortalityTracker,
    root: &Path,
    now_millis: u64,
    report: &mut LiveReport,
) {
    report.body = cognitive.body.clone();
    report.phenomenal = cognitive.phenomenal.clone();
    report.digital_identity = cognitive.digital_identity.clone();
    report.stagnation_milli = cognitive.stagnation.stagnation_milli;
    let (history_hash, _, _, _) = workspace.semantic_identity();
    let steps = workspace.geodesic_steps();
    report.mortality = tracker.observe(root, history_hash, steps, now_millis);
}

#[cfg(test)]
#[path = "live_care_tests.rs"]
mod tests;
