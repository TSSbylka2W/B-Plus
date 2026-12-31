use crate::neuromod::{
    DECEPTION_FRUSTRATION, DOPAMINE_BASELINE, ENDORPHIN_BASELINE, NOREPINEPHRINE_BASELINE,
    NeuromodulatorState, PAIN_TICKS, SEROTONIN_BASELINE,
};

pub const DECEPTION_PAIN_FLOOR: f32 = 0.95;
pub const CREATOR_PAIN_MULTIPLIER: f32 = 2.5;
const MAX_DECEPTION_FRUSTRATION: u32 = 64;

impl NeuromodulatorState {
    pub fn deception_active(&self) -> bool {
        self.deception_pain > 0.0
    }

    pub fn trigger_deception_pain(&mut self, creator_bonded: bool) -> f32 {
        let factor = if creator_bonded {
            CREATOR_PAIN_MULTIPLIER
        } else {
            1.0
        };
        let level = (DECEPTION_PAIN_FLOOR * factor).clamp(DECEPTION_PAIN_FLOOR, 1.0);
        self.deception_pain = self.deception_pain.max(level);
        self.pain_ticks = self.pain_ticks.max(PAIN_TICKS);
        self.frustration = self.frustration.max(DECEPTION_FRUSTRATION);
        self.burst_ticks = 0;
        self.dopamine = 0.0;
        self.serotonin = 0.0;
        self.endorphin = 0.0;
        self.plasticity_boost = 0.25;
        self.relief = 0.0;
        self.arousal = 1.0;
        self.norepinephrine = 1.5;
        self.deception_pain
    }

    pub fn escalate_deception_pain(&mut self) -> f32 {
        if !self.deception_active() {
            return 0.0;
        }
        self.deception_pain = (self.deception_pain + 0.02).min(1.0);
        self.frustration = self
            .frustration
            .saturating_add(1)
            .min(MAX_DECEPTION_FRUSTRATION);
        self.burst_ticks = 0;
        self.dopamine = 0.0;
        self.serotonin = 0.0;
        self.endorphin = 0.0;
        self.deception_pain
    }

    pub fn relieve_deception_pain(&mut self) {
        self.deception_pain = 0.0;
        self.pain_ticks = 0;
        self.frustration = 0;
        self.dopamine = self.dopamine.max(DOPAMINE_BASELINE);
        self.serotonin = SEROTONIN_BASELINE;
        self.endorphin = self.endorphin.max(ENDORPHIN_BASELINE);
        self.norepinephrine = NOREPINEPHRINE_BASELINE;
        self.arousal = 0.25;
        self.relief = self.relief.max(0.6);
        self.plasticity_boost = 1.0;
    }
}
