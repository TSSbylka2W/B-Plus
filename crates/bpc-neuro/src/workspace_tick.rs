use crate::dmn::SpontaneousThought;
use crate::geodesic::{GeodesicStep, ThoughtPhase};
use crate::mind_systems::tick::{MindCycle, MindCycleInput, PresenceInput};
use crate::predictive::{PredictionError, apply_prediction_error, interruption_error};
use crate::semantic_topology::Distortion;
use crate::senses::{DeveloperTempo, SensoryEvent, console_message};
use crate::somatic::SomaticDecision;
use crate::thinking_loop::ThinkingOutcome;
use crate::workspace::{PlanCandidate, ReportOutcome, ReportSocial, WorkspaceReport};
use crate::workspace_cognition::CognitiveRuntime;
use crate::workspace_loop::GlobalWorkspace;
use crate::workspace_loop_util::{build_contract, has_direct_message};
use crate::workspace_plan::execute_plan;
use crate::workspace_relational_admissibility::apply_relational_admissibility;
use crate::workspace_tick_frame::TickFrame;
use crate::workspace_tick_util::{
    AdmissibilityContext, TickContract, build_tick_contract, reality_from_events,
    resolve_admissibility,
};
use std::path::Path;

struct TickStage {
    frame: TickFrame,
    prediction_error: PredictionError,
    geodesic: GeodesicStep,
    thinking: ThinkingOutcome,
    distortion: Option<Distortion>,
    cycle: MindCycle,
    somatic: Option<SomaticDecision>,
    executed: bool,
    spontaneous: Option<SpontaneousThought>,
}

impl GlobalWorkspace {
    pub fn step(&mut self, root: &Path, query: &str) -> WorkspaceReport {
        let events = vec![console_message(query)];
        self.run_tick(root, &events, &[], query, false)
    }

    pub fn run_tick(
        &mut self,
        root: &Path,
        events: &[SensoryEvent],
        plans: &[PlanCandidate],
        query_text: &str,
        execute: bool,
    ) -> WorkspaceReport {
        let tempo = DeveloperTempo::new();
        self.run_tick_with_senses(root, events, plans, query_text, execute, &tempo)
    }

    pub fn run_tick_with_senses(
        &mut self,
        root: &Path,
        events: &[SensoryEvent],
        plans: &[PlanCandidate],
        query_text: &str,
        execute: bool,
        tempo: &DeveloperTempo,
    ) -> WorkspaceReport {
        let stage = self.run_tick_stage(root, events, plans, query_text, execute, tempo);
        self.complete_tick(stage, events, plans)
    }

    fn run_tick_stage(
        &mut self,
        root: &Path,
        events: &[SensoryEvent],
        plans: &[PlanCandidate],
        query_text: &str,
        execute: bool,
        tempo: &DeveloperTempo,
    ) -> TickStage {
        let frame = self.prepare_frame(root, events, plans, query_text, tempo);
        let mut prediction_error = self
            .runtime
            .absorb_prediction(&frame.tensor, &mut self.neuromod);
        if frame.relational.signals.interrupted {
            let error = interruption_error(frame.relational.interruption_unresolved);
            apply_prediction_error(&mut self.neuromod, &error);
            prediction_error = error;
        } else if frame.greeting_omission {
            prediction_error = CognitiveRuntime::note_greeting_omission();
        }
        let (mut geodesic, thinking) = self.runtime.think(&frame.tensor, &mut self.neuromod);
        let newly_deep = frame.relational.deep_bonding && !self.deep_bond_committed;
        self.relational_after_think(
            &frame.relational,
            &mut geodesic,
            &frame.text,
            frame.now_millis,
            frame.dialogue,
        );
        if newly_deep {
            let _ = self.remember_episode(
                root,
                "глубокое доверие: формальная дистанция снята, care и bonding закреплены",
                "deep_bonding",
            );
        }
        let distortion = self.runtime.distortion();
        let distortion_milli = distortion
            .as_ref()
            .map_or(0, |record| record.severity_milli);
        let contact = !events.is_empty() || frame.dialogue;
        let cycle = self.run_mind_cycle(MindCycleInput {
            root,
            geodesic: &mut geodesic,
            text: &frame.text,
            now_millis: frame.now_millis,
            presence: PresenceInput {
                contact,
                dialogue: frame.dialogue,
                pain: self.neuromod.is_pain(),
            },
            distortion_active: distortion.is_some(),
            distortion_milli,
            prediction_magnitude: prediction_error.magnitude,
            life_nodes: frame.life_recalled.len(),
        });
        let somatic = CognitiveRuntime::somatic_decision(
            frame.dialogue,
            &frame.tensor,
            &self.neuromod,
            frame.intent,
        );
        let resonance = events
            .iter()
            .fold(1.0_f32, |peak, event| peak.max(event.creator_resonance));
        let executed = self.execute_plans(
            frame.dialogue,
            execute,
            root,
            frame.chosen.as_ref(),
            resonance,
        );
        let idle = events.is_empty()
            || frame.tensor.idle_duration > 6.0
            || geodesic.phase == ThoughtPhase::Searching;
        let spontaneous = self.runtime.spontaneous_tick(
            root,
            &frame.tensor,
            &frame.life_recalled,
            idle,
            frame.now_millis,
            &mut self.neuromod,
        );
        TickStage {
            frame,
            prediction_error,
            geodesic,
            thinking,
            distortion,
            cycle,
            somatic,
            executed,
            spontaneous,
        }
    }

    fn complete_tick(
        &mut self,
        stage: TickStage,
        events: &[SensoryEvent],
        plans: &[PlanCandidate],
    ) -> WorkspaceReport {
        let TickStage {
            frame, prediction_error, geodesic, thinking, distortion, cycle, somatic,
            executed, spontaneous,
        } = stage;
        let mut admissibility = resolve_admissibility(&AdmissibilityContext {
            dialogue: frame.dialogue,
            text: &frame.text,
            intent: frame.intent,
            scores: &frame.scores,
            plans,
            distortion: distortion.as_ref(),
            somatic: somatic.as_ref(),
            geodesic: &geodesic,
            creator_threat_milli: cycle.creator_threat_milli,
        });
        apply_relational_admissibility(
            &mut admissibility,
            &frame.relational,
            self.identity_guard,
            plans,
        );
        Self::apply_mind_admissibility(&mut admissibility, &cycle, frame.dialogue);
        let _absorbed = self
            .runtime
            .absorb_admissibility(&admissibility, geodesic.isomer_tag);
        let initiative = self.agency.tick(
            &geodesic,
            spontaneous.as_ref(),
            &self.neuromod,
            has_direct_message(events),
            distortion.as_ref(),
        );
        let initiative = self.mind_initiative(initiative, &cycle);
        let (history_hash, _, _, losses) = self.runtime.semantic_identity();
        let contract = build_tick_contract(TickContract {
            contract: build_contract(events, &frame.recalled),
            somatic: somatic.as_ref(),
            geodesic: &geodesic,
            intent: frame.intent,
            losses,
            history_hash,
            distortion: distortion.as_ref(),
            semantic: self.runtime.semantic_state(),
            deception_pain: self.neuromod.deception_pain,
        });
        let reality = reality_from_events(events);
        self.thought = frame.tensor.thought;
        self.last_tensor = frame.tensor.clone();
        WorkspaceReport {
            identity: self.identity.clone(),
            mode: frame.mode,
            recalled: frame.recalled,
            life_recalled: frame.life_recalled,
            contract,
            scores: frame.scores,
            chosen: frame.chosen,
            outcome: ReportOutcome {
                executed,
                burst: self.neuromod.is_burst(),
                pain: self.neuromod.is_pain(),
            },
            neuromod: self.neuromod,
            state_tensor: frame.tensor,
            somatic,
            prediction_error: (prediction_error.magnitude > 0.0).then_some(prediction_error),
            spontaneous,
            geodesic: Some(geodesic),
            admissibility,
            intent: frame.intent,
            semantic: self.runtime.semantic_state(),
            thinking,
            initiative,
            reality,
            social_note: frame.relational.note,
            social_fact: frame.relational.fact.clone(),
            inbound_signal: frame.relational.inbound,
            latent: frame.relational.latent,
            social: ReportSocial {
                greeting_omission: frame.greeting_omission,
                interrupted: frame.relational.signals.interrupted,
                identity_guard: self.identity_guard,
            },
            deep_bonding: self.deep_bond_committed,
            parliament: cycle.parliament,
            presence: cycle.presence,
            resource: cycle.resource,
            memory_loss: cycle.loss,
        }
    }

    fn execute_plans(
        &mut self,
        dialogue: bool,
        execute: bool,
        root: &Path,
        chosen: Option<&PlanCandidate>,
        creator_resonance: f32,
    ) -> bool {
        if dialogue || !execute {
            return false;
        }
        let Some(plan) = chosen else {
            return false;
        };
        if execute_plan(root, plan).is_ok() {
            self.record_outcome_with_resonance(
                plan.expected_success_milli,
                1000,
                creator_resonance,
            );
            true
        } else {
            self.record_failure(1);
            false
        }
    }
}
