use crate::geodesic::ThoughtPhase;
use crate::liquid_time::u32_to_f32;
use crate::mind_systems::tick::{MindCycleInput, PresenceInput};
use crate::predictive::{apply_prediction_error, interruption_error};
use crate::senses::{DeveloperTempo, SensoryEvent};
use crate::workspace::PlanCandidate;
use crate::workspace_cognition::CognitiveRuntime;
use crate::workspace_loop::GlobalWorkspace;
use crate::workspace_tick::TickStage;
use std::path::Path;
use std::time::Instant;

struct StageFoundation {
    frame: crate::workspace_tick_frame::TickFrame,
    prediction_error: crate::predictive::PredictionError,
    geodesic: crate::geodesic::GeodesicStep,
    thinking: crate::thinking_loop::ThinkingOutcome,
    liquid: crate::liquid_time::LiquidSnapshot,
}

impl GlobalWorkspace {
    fn prepare_stage(
        &mut self,
        root: &Path,
        events: &[SensoryEvent],
        plans: &[PlanCandidate],
        query_text: &str,
        tempo: &DeveloperTempo,
    ) -> StageFoundation {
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
        let external =
            u32_to_f32(u32::try_from(self.external_resonance_milli.max(0)).unwrap_or(0)) / 1000.0;
        let dialogue_boost = if frame.dialogue { 0.8 } else { 0.0 };
        let liquid_input = external
            .mul_add(1.6, prediction_error.magnitude.mul_add(0.7, dialogue_boost))
            .min(4.0);
        let liquid = self.liquid.advance(Instant::now(), liquid_input);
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
        StageFoundation {
            frame,
            prediction_error,
            geodesic,
            thinking,
            liquid,
        }
    }

    pub(crate) fn run_tick_stage(
        &mut self,
        root: &Path,
        events: &[SensoryEvent],
        plans: &[PlanCandidate],
        query_text: &str,
        execute: bool,
        tempo: &DeveloperTempo,
    ) -> TickStage {
        let StageFoundation {
            frame,
            prediction_error,
            mut geodesic,
            thinking,
            liquid,
        } = self.prepare_stage(root, events, plans, query_text, tempo);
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
        let memories = crate::priming::vault_memories(root);
        let primed = self
            .priming
            .observe(frame.now_millis, &frame.text, &memories);
        let imagined = self
            .imagination
            .observe(&crate::imagination::ImaginationInput {
                root,
                thought: &frame.tensor.thought,
                neuromod: &self.neuromod,
                primed: primed.as_ref(),
                spontaneous: spontaneous.as_ref(),
                idle,
                now_millis: frame.now_millis,
            });
        let (phenomenal, world_model) = self.observe_consciousness_stage(
            frame.now_millis,
            &geodesic,
            &cycle,
            &frame.tensor.thought,
            imagined.as_ref(),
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
            liquid,
            primed,
            imagined,
            phenomenal,
            world_model,
        }
    }
}
