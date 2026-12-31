use crate::live::LiveReport;
use crate::live_voice;
use crate::spike_runtime::SpikeRuntime;
use crate::workspace::{GlobalWorkspace, WorkspaceReport};
use std::path::Path;

pub(crate) fn sync_spike(
    spike: &SpikeRuntime,
    workspace: &mut GlobalWorkspace,
    report: &mut LiveReport,
    active: bool,
) {
    let snapshot = spike.snapshot();
    report.spike_threads = snapshot.thread_count;
    report.resonance_milli = snapshot.resonance_milli;
    report.liquid_phase_milli = snapshot.liquid.phase_milli;
    workspace.apply_resonance_feedback(snapshot.resonance_milli, snapshot.synchrony_milli);
    if active {
        spike.stimulate_input(1.6);
    }
}

pub(crate) fn speak_query(
    spike: &SpikeRuntime,
    root: &Path,
    query: &str,
    report: &mut LiveReport,
) {
    spike.stimulate_input(3.0);
    match live_voice::reply(root, query, 128) {
        Ok(answer) => report.last_voice = answer,
        Err(error) => report.voice_error = error.to_string(),
    }
}

pub(crate) fn speak_initiative(root: &Path, report: &WorkspaceReport, live: &mut LiveReport) {
    if !live.initiative_message.is_empty() || report.initiative.is_none() {
        return;
    }
    match live_voice::initiative_message(root, report, 96) {
        Ok(Some(message)) => live.initiative_message = message,
        Ok(None) => {}
        Err(error) => live.voice_error = error.to_string(),
    }
}
