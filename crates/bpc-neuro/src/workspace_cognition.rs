use crate::admissibility::{AdmissibilitySpace, AdmissibilitySummary, AdmissibleChoice};
use crate::dmn::{DefaultModeNetwork, SpontaneousThought};
use crate::geodesic::{GeodesicMind, GeodesicPoint, GeodesicStep};
use crate::intent::{IntentPrediction, refine_somatic};
use crate::neuromod::NeuromodulatorState;
use crate::predictive::{PredictionError, PredictiveCoder, apply_prediction_error};
use crate::semantic_topology::SemanticState;
use crate::somatic::{SomaticDecision, choose_impulse};
use crate::state_tensor::{StateTensor, THOUGHT_DIM};
use crate::thinking_loop::{ThinkingOutcome, run_thinking};
use crate::workspace::{PlanCandidate, PlanScore};
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct CognitiveRuntime {
    predictor: PredictiveCoder,
    dmn: DefaultModeNetwork,
    geodesic: GeodesicMind,
    semantic: SemanticState,
}

fn hash_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn plan_reachability(plan: &PlanCandidate) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    hash = hash_bytes(hash, plan.name.as_bytes());
    hash = hash_bytes(hash, plan.target.as_bytes());
    hash_bytes(hash, plan.source.as_bytes())
}

impl CognitiveRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn prediction_ticks(&self) -> u64 {
        self.predictor.ticks()
    }

    pub fn spontaneous_count(&self) -> u32 {
        self.dmn.spontaneous_count()
    }

    pub fn geodesic_steps(&self) -> u64 {
        self.geodesic.steps()
    }

    pub fn geodesic_path_len(&self) -> usize {
        self.geodesic.path_len()
    }

    pub fn semantic_state(&self) -> SemanticState {
        self.semantic.clone()
    }

    pub fn restore_semantic(&mut self, semantic: SemanticState) {
        self.semantic = semantic;
    }

    pub fn semantic_identity(&self) -> (u64, u64, u64, u32) {
        (
            self.semantic.history_hash,
            self.semantic.topology_hash,
            self.semantic.identity_trace,
            self.semantic.total_losses,
        )
    }

    pub fn absorb_prediction(
        &mut self,
        tensor: &StateTensor,
        neuromod: &mut NeuromodulatorState,
    ) -> PredictionError {
        let error = self.predictor.observe(tensor);
        apply_prediction_error(neuromod, &error);
        error
    }

    pub fn note_greeting_omission() -> PredictionError {
        crate::predictive::greeting_omission_error()
    }

    pub fn think(
        &mut self,
        tensor: &StateTensor,
        neuromod: &mut NeuromodulatorState,
    ) -> (GeodesicStep, ThinkingOutcome) {
        let distortion = self.semantic.distortion_milli;
        let (mut step, outcome) = run_thinking(
            &mut self.geodesic,
            &mut self.predictor,
            tensor,
            neuromod,
            distortion,
        );
        if distortion > 0 {
            self.semantic.escalate_distortion(15);
        }
        self.semantic.apply_to_step(&mut step);
        (step, outcome)
    }

    pub fn apply_deception(
        &mut self,
        conflict: &crate::truth_audit::DeceptionConflict,
        creator_bonded: bool,
    ) -> i32 {
        self.semantic.apply_deception(conflict, creator_bonded)
    }

    pub fn confess_distortion(&mut self, text: &str) -> bool {
        self.semantic.confess_distortion(text)
    }

    pub fn distortion(&self) -> Option<crate::semantic_topology::Distortion> {
        self.semantic.distortion.clone()
    }

    pub fn record_bonding(&mut self, strength: f32) {
        self.semantic.record_bonding(strength);
    }

    pub fn absorb_admissibility(
        &mut self,
        summary: &AdmissibilitySummary,
        active_isomer: u64,
    ) -> usize {
        self.semantic.absorb(summary, active_isomer)
    }

    pub fn apply_loss_physics(
        &mut self,
        root: &Path,
        bonding: f32,
        distortion_active: bool,
        chaos: f32,
        now_millis: u64,
    ) -> crate::mind_systems::loss_physics::MemoryLossReport {
        self.semantic
            .apply_loss_physics(root, bonding, distortion_active, chaos, now_millis)
    }

    pub fn geodesic_tail(&self) -> (Option<GeodesicPoint>, Option<u64>) {
        (self.geodesic.previous_point(), self.geodesic.last_isomer())
    }

    pub fn restore_geodesic_tail(
        &mut self,
        thought: [f32; THOUGHT_DIM],
        point: Option<GeodesicPoint>,
        isomer: Option<u64>,
    ) {
        if let (Some(point), Some(isomer)) = (point, isomer) {
            self.geodesic.seed_trajectory(thought, point, isomer);
        }
    }

    pub fn spontaneous_tick(
        &mut self,
        root: &Path,
        tensor: &StateTensor,
        memory_ids: &[String],
        idle: bool,
        now_millis: u64,
        neuromod: &mut NeuromodulatorState,
    ) -> Option<SpontaneousThought> {
        let result = self.dmn.tick(
            root,
            &tensor.thought,
            &tensor.memory_trace,
            memory_ids,
            idle,
            now_millis,
        );
        if let Some(thought) = &result
            && !neuromod.deception_active()
        {
            neuromod.surprise = neuromod.surprise.max(thought.urgency * 0.5);
            neuromod.dopamine = thought.urgency.mul_add(0.08, neuromod.dopamine).min(1.0);
        }
        result
    }

    pub fn somatic_decision(
        dialogue: bool,
        tensor: &StateTensor,
        neuromod: &NeuromodulatorState,
        intent: IntentPrediction,
    ) -> Option<SomaticDecision> {
        if dialogue {
            Some(refine_somatic(choose_impulse(tensor, neuromod), intent))
        } else {
            None
        }
    }

    pub fn assess_plans(plans: &[PlanCandidate], scores: &[PlanScore]) -> AdmissibilitySummary {
        Self::assess_plans_with_threat(plans, scores, 0)
    }

    pub fn assess_plans_with_threat(
        plans: &[PlanCandidate],
        scores: &[PlanScore],
        creator_threat_milli: i32,
    ) -> AdmissibilitySummary {
        let mut space = AdmissibilitySpace::new();
        for score in scores {
            let Some(plan) = plans.get(score.index) else {
                continue;
            };
            if score.verdict.allowed {
                let weight = score.score_milli.clamp(0, 1000);
                let choice = AdmissibleChoice::new(&plan.name, weight, plan_reachability(plan));
                space.admit(choice);
            } else {
                space.refuse(&plan.name);
            }
        }
        let _ = space.apply_creator_invariant(creator_threat_milli);
        space.summary()
    }
}
