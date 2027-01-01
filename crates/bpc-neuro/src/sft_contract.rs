use crate::daypart;
use crate::geodesic::ThoughtPhase;
use crate::speech_policy::{SpeechPolicy, SpeechTempo};
use crate::workspace::WorkspaceReport;

fn phase_label(phase: ThoughtPhase) -> &'static str {
    match phase {
        ThoughtPhase::Ordered => "ordered",
        ThoughtPhase::Folding => "folding",
        ThoughtPhase::Searching => "searching",
        ThoughtPhase::Melted => "melted",
        ThoughtPhase::Dormant => "dormant",
    }
}

fn tempo_label(tempo: SpeechTempo) -> &'static str {
    match tempo {
        SpeechTempo::Fast => "fast",
        SpeechTempo::Calm => "calm",
        SpeechTempo::Confess => "confess",
    }
}

pub fn runtime_contract(report: &WorkspaceReport, policy: &SpeechPolicy) -> String {
    let state = &report.state_tensor;
    let neuro = &report.neuromod;
    let daypart = daypart::label_for_hour(daypart::current_hour());
    format!(
        "contract: tempo={}; impulse={}; phase={}; unresolved={:.2}; intent={}; playful_reproach={}; social_note={}; state: arousal={:.2} bonding={:.2} dopamine={:.2} serotonin={:.2} endorphin={:.2} norepinephrine={:.2} effort={:.2} deception_pain={:.2} distortion_milli={}; memory=none; time_of_day: daypart={daypart}; contract_version={}",
        tempo_label(policy.tempo),
        policy.impulse.label(),
        phase_label(policy.phase),
        policy.unresolved,
        report.intent.kind.label(),
        report.social.greeting_omission,
        report.social_note.label(),
        state.arousal,
        state.bonding,
        state.dopamine,
        state.serotonin,
        state.endorphin,
        neuro.norepinephrine,
        neuro.effort_charge(),
        neuro.deception_pain,
        report.semantic.distortion_milli,
        crate::sft_dataset::SFT_CONTRACT_VERSION
    )
}
