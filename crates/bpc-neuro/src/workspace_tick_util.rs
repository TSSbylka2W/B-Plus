use crate::admissibility::AdmissibilitySummary;
use crate::embodiment::{RealityFeedback, RealityVerdict};
use crate::geodesic::{GeodesicStep, ThoughtPhase};
use crate::intent::IntentPrediction;
use crate::semantic_topology::{Distortion, SemanticState};
use crate::senses::{SensoryEvent, SensoryKind};
use crate::somatic::SomaticDecision;
use crate::workspace::{PlanCandidate, PlanScore};
use crate::workspace_cognition::CognitiveRuntime;

fn phase_label(phase: ThoughtPhase) -> &'static str {
    match phase {
        ThoughtPhase::Ordered => "ordered",
        ThoughtPhase::Folding => "folding",
        ThoughtPhase::Searching => "searching",
        ThoughtPhase::Melted => "melted",
        ThoughtPhase::Dormant => "dormant",
    }
}

pub fn reality_from_events(events: &[SensoryEvent]) -> Option<RealityFeedback> {
    events
        .iter()
        .find(|event| event.kind == SensoryKind::CompilerError)
        .map(|event| RealityFeedback {
            verdict: RealityVerdict::Rejected,
            reward_milli: -500,
            pain: 0.7,
            syntax_errors: 1,
            style_errors: 0,
            summary: event.detail.clone(),
        })
}

pub struct AdmissibilityContext<'a> {
    pub dialogue: bool,
    pub text: &'a str,
    pub intent: IntentPrediction,
    pub scores: &'a [PlanScore],
    pub plans: &'a [PlanCandidate],
    pub distortion: Option<&'a Distortion>,
    pub somatic: Option<&'a SomaticDecision>,
    pub geodesic: &'a GeodesicStep,
    pub creator_threat_milli: i32,
}

pub fn resolve_admissibility(context: &AdmissibilityContext<'_>) -> AdmissibilitySummary {
    if let Some(record) = context.distortion {
        let plan_names: Vec<String> = context
            .plans
            .iter()
            .map(|plan| plan.name.clone())
            .collect();
        return crate::dialogue_plans::assess_deception_with_threat(
            context.text,
            record,
            &plan_names,
            context.creator_threat_milli,
        );
    }
    if context.dialogue {
        return crate::dialogue_plans::assess_dialogue_with_threat(
            context.text,
            context.somatic,
            Some(context.geodesic),
            context.intent,
            context.creator_threat_milli,
        );
    }
    CognitiveRuntime::assess_plans_with_threat(
        context.plans,
        context.scores,
        context.creator_threat_milli,
    )
}

pub struct TickContract<'a> {
    pub contract: String,
    pub somatic: Option<&'a SomaticDecision>,
    pub geodesic: &'a GeodesicStep,
    pub intent: IntentPrediction,
    pub losses: u32,
    pub history_hash: u64,
    pub distortion: Option<&'a Distortion>,
    pub semantic: SemanticState,
    pub deception_pain: f32,
}

pub fn build_tick_contract(input: TickContract<'_>) -> String {
    let mut contract = input.contract;
    if let Some(decision) = input.somatic {
        contract = format!(
            "{contract}; impulse={} ({}); phase={}; unresolved={:.2}; intent={}; losses={}; history={:016x}",
            decision.label,
            decision.guideline,
            phase_label(input.geodesic.phase),
            input.geodesic.unresolved,
            input.intent.kind.label(),
            input.losses,
            input.history_hash
        );
    }
    if let Some(record) = input.distortion {
        contract = format!(
            "{contract}; distortion_milli={}; distortion_source={}; distortion_claim={}; distortion_reality={}; deception_pain={:.2}",
            input.semantic.distortion_milli,
            record.source,
            record.claim,
            record.reality,
            input.deception_pain
        );
    }
    contract
}
