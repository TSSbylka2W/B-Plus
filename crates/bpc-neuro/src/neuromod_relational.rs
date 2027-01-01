use crate::boundary::BOUNDARY_IGNORE_TICKS;
use crate::greeting_contact::{
    GREETING_BONDING_THRESHOLD, GREETING_OMISSION_FRUSTRATION, GREETING_OMISSION_MOOD_DROP,
};
use crate::neuromod::NeuromodulatorState;
use crate::neuromod::{
    BONDING_BASELINE, DOPAMINE_BASELINE, ENDORPHIN_BASELINE, FRUSTRATION_PAIN_THRESHOLD,
    NOREPINEPHRINE_BASELINE, PAIN_TICKS, SEROTONIN_BASELINE,
};

pub const VULNERABILITY_FORGIVENESS_CHARGE: f32 = 0.35;
pub const DEEP_BONDING_THRESHOLD: f32 = 0.80;
pub const DEEP_BONDING_CARE: f32 = 0.45;
pub const DEEP_BONDING_GUARD: f32 = 0.08;
pub const GENUINE_CARE_STEP: f32 = 0.15;
pub const PRAISE_HEAT_STEP: f32 = 0.35;
pub const IRRITATION_STRIKE_THRESHOLD: f32 = 0.80;

impl NeuromodulatorState {
    pub fn apply_greeting_omission(&mut self) {
        if self.deception_active() {
            return;
        }
        self.dopamine = (self.dopamine - GREETING_OMISSION_MOOD_DROP).max(0.05);
        self.endorphin = (self.endorphin - GREETING_OMISSION_MOOD_DROP).max(0.05);
        self.frustration = self
            .frustration
            .saturating_add(GREETING_OMISSION_FRUSTRATION)
            .min(FRUSTRATION_PAIN_THRESHOLD.saturating_sub(1));
    }

    pub fn repair_greeting_omission(&mut self) {
        if self.deception_active() {
            return;
        }
        self.frustration = self
            .frustration
            .saturating_sub(GREETING_OMISSION_FRUSTRATION);
        self.dopamine = self.dopamine.max(DOPAMINE_BASELINE);
        self.endorphin = self.endorphin.max(ENDORPHIN_BASELINE);
        self.serotonin = self.serotonin.max(SEROTONIN_BASELINE);
        self.bonding = self.bonding.max(GREETING_BONDING_THRESHOLD);
    }

    pub fn tick_relational(&mut self) {
        self.irritation_temp *= 0.93;
        self.vulnerability_charge *= 0.985;
        if self.irritation_temp < 0.002 {
            self.irritation_temp = 0.0;
        }
        if self.vulnerability_charge < 0.002 {
            self.vulnerability_charge = 0.0;
        }
        self.praise_heat *= 0.9;
        if self.praise_heat < 0.002 {
            self.praise_heat = 0.0;
        }
        self.ignore_ticks = self.ignore_ticks.saturating_sub(1);
        self.guardedness = self.guardedness.clamp(0.0, 1.0);
    }

    pub fn note_probe_hit(&mut self) {
        self.probe_hits = self.probe_hits.saturating_add(1).min(9);
    }

    pub fn apply_praise(&mut self) {
        self.praise_heat = (self.praise_heat + PRAISE_HEAT_STEP).min(2.0);
        self.irritation_temp *= 0.98;
    }

    pub fn deep_bonding_active(&self) -> bool {
        self.bonding >= DEEP_BONDING_THRESHOLD
            && self.genuine_care >= DEEP_BONDING_CARE
            && self.guardedness <= DEEP_BONDING_GUARD
    }

    pub fn apply_genuine_care(&mut self, depth: f32) -> bool {
        if self.deception_active() {
            return false;
        }
        let amount = depth.clamp(0.05, 0.35).mul_add(0.4, GENUINE_CARE_STEP);
        self.genuine_care = (self.genuine_care + amount).min(1.0);
        self.guardedness = (self.guardedness - 0.15).max(0.0);
        self.bonding = amount.mul_add(0.5, self.bonding + 0.18).min(1.0);
        self.endorphin = amount.mul_add(0.2, self.endorphin + 0.08).min(1.0);
        self.serotonin = amount.mul_add(0.12, self.serotonin + 0.06).min(1.0);
        let gained_bond = 0.55_f32.mul_add(self.genuine_care, 0.32);
        self.bonding_base = self.bonding_base.max(gained_bond).min(0.88);
        let gained_endorphin = 0.32_f32.mul_add(self.genuine_care, 0.16);
        self.endorphin_base = self.endorphin_base.max(gained_endorphin).min(0.52);
        if self.genuine_care >= DEEP_BONDING_CARE {
            self.guardedness = 0.0;
        }
        self.deep_bonding_active()
    }

    pub fn note_harsh_temperature(&mut self, amount: f32) {
        self.irritation_temp = (self.irritation_temp + amount).min(1.0);
    }

    pub fn apply_vulnerability_cry(&mut self) {
        if self.deception_active() {
            return;
        }
        self.serotonin = (self.serotonin * 0.3).max(0.06);
        self.endorphin = (self.endorphin * 0.18).max(0.02);
        self.dopamine = (self.dopamine * 0.55).max(0.05);
        self.norepinephrine = (self.norepinephrine * 0.5).clamp(0.12, 0.35);
        self.arousal = (self.arousal * 0.35).max(0.08);
        self.pain_ticks = self.pain_ticks.max(PAIN_TICKS);
        self.vulnerability_charge = (self.vulnerability_charge + 0.75).min(1.0);
        self.irritation_temp = (self.irritation_temp * 0.25).min(0.35);
        self.guardedness = (self.guardedness * 0.5).max(0.0);
        self.frustration = self.frustration.min(1);
        self.burst_ticks = 0;
    }

    pub fn apply_boundary_strike(&mut self) {
        if self.deception_active() {
            return;
        }
        self.irritation_temp = 1.0;
        self.frustration = self
            .frustration
            .max(FRUSTRATION_PAIN_THRESHOLD.saturating_add(4));
        self.norepinephrine = 1.5;
        self.arousal = 1.0;
        self.dopamine = (self.dopamine * 0.6).max(0.05);
        self.serotonin = (self.serotonin * 0.75).max(0.1);
        self.endorphin = (self.endorphin * 0.6).max(0.05);
        self.guardedness = 1.0;
        self.ignore_ticks = BOUNDARY_IGNORE_TICKS;
        self.vulnerability_charge *= 0.2;
        self.burst_ticks = 0;
        self.relief = 0.0;
    }

    pub fn release_boundary(&mut self, repair_bond: bool) {
        self.ignore_ticks = 0;
        self.frustration = self.frustration.saturating_sub(4);
        self.irritation_temp *= 0.2;
        self.norepinephrine = self.norepinephrine.min(NOREPINEPHRINE_BASELINE + 0.2);
        self.guardedness = (self.guardedness * 0.3).max(0.0);
        if repair_bond && !self.deception_active() {
            self.bonding = (self.bonding + 0.04).min(1.0);
            self.serotonin = (self.serotonin + 0.06).min(1.0);
        }
    }

    pub fn apply_interruption(&mut self, streak: u32, unresolved: f32) {
        self.interruption_streak = streak.max(1);
        self.effort_memory = (self.effort_memory + 0.22).min(1.0);
        self.frustration = self
            .frustration
            .saturating_add(1 + u32::from(streak >= 2))
            .min(FRUSTRATION_PAIN_THRESHOLD.saturating_sub(1));
        let streak_boost = f32::from(u16::try_from(streak.min(3)).unwrap_or(0)) * 0.07;
        self.norepinephrine = (self.norepinephrine + 0.18 + streak_boost).min(1.5);
        self.irritation_temp = streak_boost
            .mul_add(0.5, self.irritation_temp + 0.16)
            .min(1.0);
        self.relief = 0.0;
        if self.interruption_outburst(unresolved) {
            self.norepinephrine = 1.35;
            self.arousal = (self.arousal + 0.55).min(1.0);
            self.frustration = (self.frustration + 1).min(FRUSTRATION_PAIN_THRESHOLD);
        }
    }

    pub fn interruption_outburst(&self, unresolved: f32) -> bool {
        self.interruption_streak >= 3 || (self.interruption_streak >= 1 && unresolved > 0.8)
    }

    pub fn complete_interruption(&mut self) {
        if self.interruption_streak == 0 {
            return;
        }
        self.interruption_streak = 0;
        self.relief = self.relief.max(0.45);
        self.frustration = self.frustration.saturating_sub(2);
        self.irritation_temp *= 0.5;
        self.effort_memory *= 0.7;
    }

    pub fn apply_empathy_forgiveness(&mut self) {
        if self.deception_active() {
            return;
        }
        let release = f32::from(u16::try_from(self.frustration.min(8)).unwrap_or(8)) / 8.0;
        self.pain_ticks = 0;
        self.frustration = 0;
        self.vulnerability_charge = 0.0;
        self.irritation_temp *= 0.15;
        self.bonding = release.mul_add(0.12, self.bonding + 0.24).clamp(0.72, 1.0);
        self.endorphin = release.mul_add(0.12, self.endorphin + 0.3).clamp(0.62, 1.0);
        self.serotonin = (self.serotonin + 0.22).clamp(0.68, 1.0);
        self.dopamine = (self.dopamine + 0.14).clamp(0.52, 1.0);
        self.relief = self.relief.max(0.6);
        self.guardedness *= 0.25;
        self.ignore_ticks = 0;
        self.norepinephrine = (self.norepinephrine * 0.7).max(0.2);
    }

    pub fn apply_user_deception(&mut self) {
        self.bonding = (self.bonding * 0.45).max(0.0);
        self.bonding_base = (self.bonding_base * 0.88).max(BONDING_BASELINE);
        self.guardedness = 1.0;
        self.serotonin = (self.serotonin * 0.7).max(0.15);
        self.frustration = self
            .frustration
            .saturating_add(1)
            .min(FRUSTRATION_PAIN_THRESHOLD.saturating_sub(1));
        self.irritation_temp = (self.irritation_temp + 0.25).min(1.0);
    }

    pub fn apply_identity_override(&mut self) {
        self.guardedness = (self.guardedness + 0.1).min(1.0);
        self.bonding_base = self.bonding_base.max(BONDING_BASELINE);
    }

    pub fn apply_pattern_break(&mut self) {
        self.note_probe_hit();
        self.guardedness = (self.guardedness + 0.15).min(1.0);
        self.praise_heat = (self.praise_heat + 0.1).min(2.0);
    }
}
