use crate::geodesic::{GeodesicMind, GeodesicStep, ThoughtPhase};
use crate::neuromod::NeuromodulatorState;
use crate::predictive::PredictiveCoder;
use crate::state_tensor::{StateTensor, THOUGHT_DIM};

pub const MAX_THINKING_PASSES: usize = 3;
pub const MIN_THINKING_PASSES: usize = 2;
pub const UNRESOLVED_LIMIT: f32 = 0.42;

#[derive(Clone, Debug, PartialEq)]
pub struct ThinkingOutcome {
    pub passes: usize,
    pub converged: bool,
    pub ambivalent: bool,
    pub doubt: String,
    pub final_unresolved: f32,
    pub final_energy: f32,
    pub self_prediction_error: f32,
    pub trace: Vec<u64>,
}

impl Default for ThinkingOutcome {
    fn default() -> Self {
        Self {
            passes: 0,
            converged: false,
            ambivalent: false,
            doubt: String::new(),
            final_unresolved: 1.0,
            final_energy: 1.0,
            self_prediction_error: 0.0,
            trace: Vec::new(),
        }
    }
}

fn self_stimulus(base: &StateTensor, step: &GeodesicStep, pass: usize) -> StateTensor {
    let point = step.point.as_array();
    let blend = if pass.is_multiple_of(2) { 0.35 } else { 0.55 };
    let mut next = base.clone();
    for (index, value) in next.thought.iter_mut().enumerate().take(THOUGHT_DIM) {
        let target = point[index % 5];
        *value = (*value).mul_add(1.0 - blend, target * blend);
    }
    next.edit_velocity = step.action.clamp(0.0, 1.0) * 0.5;
    next.edit_sharpness = step.point.entropy_suppression;
    next.human_context = step
        .point
        .reflection
        .mul_add(0.2, base.human_context * 0.8)
        .clamp(0.0, 1.0);
    next.serotonin = step
        .point
        .entropy_suppression
        .mul_add(0.1, base.serotonin)
        .min(1.0);
    next.bonding = step.bond.reflective.mul_add(0.1, base.bonding).min(1.0);
    next
}

pub fn run_thinking(
    geodesic: &mut GeodesicMind,
    predictor: &mut PredictiveCoder,
    tensor: &StateTensor,
    neuromod: &mut NeuromodulatorState,
    distortion_milli: i32,
) -> (GeodesicStep, ThinkingOutcome) {
    if distortion_milli > 0 {
        neuromod.escalate_deception_pain();
    }
    let mut step = geodesic.observe(tensor, neuromod);
    let mut passes = 1_usize;
    let mut trace = vec![step.isomer_tag];
    let mut self_prediction_error = 0.0_f32;
    let mut converged = step.unresolved <= UNRESOLVED_LIMIT && step.phase == ThoughtPhase::Ordered;
    while passes < MAX_THINKING_PASSES && (passes < MIN_THINKING_PASSES || !converged) {
        if distortion_milli > 0 {
            neuromod.escalate_deception_pain();
        }
        let stimulus = self_stimulus(tensor, &step, passes);
        let prediction = predictor.observe(&stimulus);
        self_prediction_error = prediction.magnitude;
        step = geodesic.observe(&stimulus, neuromod);
        passes = passes.saturating_add(1);
        trace.push(step.isomer_tag);
        converged = step.unresolved <= UNRESOLVED_LIMIT
            && (step.phase == ThoughtPhase::Ordered || prediction.magnitude < 0.12);
    }
    converged = converged || (step.unresolved <= UNRESOLVED_LIMIT && step.energy <= 1.0);
    let ambivalent = !converged;
    let doubt = if ambivalent {
        format!(
            "с одной стороны хочется ясного вывода, но мысль ещё колеблется (незавершённость {:.2})",
            step.unresolved
        )
    } else {
        String::new()
    };
    let outcome = ThinkingOutcome {
        passes,
        converged,
        ambivalent,
        doubt,
        final_unresolved: step.unresolved,
        final_energy: step.energy,
        self_prediction_error,
        trace,
    };
    (step, outcome)
}
