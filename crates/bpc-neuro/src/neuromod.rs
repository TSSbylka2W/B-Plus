pub const DOPAMINE_BASELINE: f32 = 0.5;
pub const NOREPINEPHRINE_BASELINE: f32 = 0.5;
pub const SEROTONIN_BASELINE: f32 = 0.6;
pub const SURPRISE_BURST_THRESHOLD: f32 = 0.25;
pub const FRUSTRATION_PAIN_THRESHOLD: u32 = 5;
pub const BURST_TICKS: u32 = 4;
pub const PAIN_TICKS: u32 = 3;
pub const AROUSAL_MAX: f32 = 1.0;
pub const BONDING_BASELINE: f32 = 0.3;
pub const ENDORPHIN_BASELINE: f32 = 0.15;
pub const DECEPTION_FRUSTRATION: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NeuromodulatorState {
    pub dopamine: f32,
    pub norepinephrine: f32,
    pub serotonin: f32,
    pub arousal: f32,
    pub endorphin: f32,
    pub bonding: f32,
    pub last_rpe: f32,
    pub surprise: f32,
    pub frustration: u32,
    pub burst_ticks: u32,
    pub pain_ticks: u32,
    pub deception_pain: f32,
    pub plasticity_boost: f32,
    pub effort_memory: f32,
    pub relief: f32,
    pub irritation_temp: f32,
    pub vulnerability_charge: f32,
    pub guardedness: f32,
    pub interruption_streak: u32,
    pub ignore_ticks: u32,
    pub genuine_care: f32,
    pub probe_hits: u32,
    pub praise_heat: f32,
    pub bonding_base: f32,
    pub endorphin_base: f32,
}

impl Default for NeuromodulatorState {
    fn default() -> Self {
        Self {
            dopamine: DOPAMINE_BASELINE,
            norepinephrine: NOREPINEPHRINE_BASELINE,
            serotonin: SEROTONIN_BASELINE,
            arousal: 0.0,
            endorphin: ENDORPHIN_BASELINE,
            bonding: BONDING_BASELINE,
            last_rpe: 0.0,
            surprise: 0.0,
            frustration: 0,
            burst_ticks: 0,
            pain_ticks: 0,
            deception_pain: 0.0,
            plasticity_boost: 1.0,
            effort_memory: 0.0,
            relief: 0.0,
            irritation_temp: 0.0,
            vulnerability_charge: 0.0,
            guardedness: 0.35,
            interruption_streak: 0,
            ignore_ticks: 0,
            genuine_care: 0.0,
            probe_hits: 0,
            praise_heat: 0.0,
            bonding_base: BONDING_BASELINE,
            endorphin_base: ENDORPHIN_BASELINE,
        }
    }
}

fn milli_unit(value: i32) -> f32 {
    let clamped = value.clamp(-1000, 1000);
    let small = i16::try_from(clamped).unwrap_or(0);
    f32::from(small) / 1000.0
}

fn small_count(value: u32) -> f32 {
    let clamped = value.min(16);
    let small = u16::try_from(clamped).unwrap_or(16);
    f32::from(small)
}

pub fn reward_prediction_error(expected_milli: i32, actual_milli: i32) -> f32 {
    milli_unit(actual_milli.saturating_sub(expected_milli)).clamp(-1.0, 1.0)
}

pub fn surprise_score(expected_milli: i32, actual_milli: i32, failed_attempts: u32) -> f32 {
    let rpe = reward_prediction_error(expected_milli, actual_milli);
    if rpe <= 0.0 {
        return 0.0;
    }
    let effort = small_count(failed_attempts.min(8)) * 0.08;
    (rpe + effort).clamp(0.0, 1.5)
}

impl NeuromodulatorState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_burst(&self) -> bool {
        self.burst_ticks > 0
    }

    pub fn is_pain(&self) -> bool {
        self.pain_ticks > 0 || self.deception_pain > 0.0
    }

    pub fn charge_tension(&mut self, amount: f32) {
        let charged = amount.clamp(0.0, 1.0);
        self.arousal = (self.arousal + charged).min(AROUSAL_MAX);
        self.norepinephrine = charged.mul_add(0.35, self.norepinephrine).min(1.5);
        self.dopamine = charged.mul_add(-0.1, self.dopamine).max(0.05);
    }

    pub fn trigger_burst(&mut self) {
        if self.deception_active() {
            return;
        }
        self.burst_ticks = BURST_TICKS;
        self.pain_ticks = 0;
        self.frustration = 0;
        self.dopamine = 1.0;
        self.endorphin = 1.0;
        self.bonding = (self.bonding + 0.15).min(1.0);
        self.serotonin = (self.serotonin + 0.2).min(1.0);
        self.plasticity_boost = self.surprise.mul_add(2.0, 3.0).clamp(3.0, 5.0);
    }

    pub fn trigger_pain(&mut self) {
        if self.deception_active() {
            self.escalate_deception_pain();
            return;
        }
        self.pain_ticks = PAIN_TICKS;
        self.burst_ticks = 0;
        self.dopamine = 0.1;
        self.norepinephrine = 1.2;
        self.serotonin = 0.2;
        self.endorphin = 0.05;
        self.arousal = 0.0;
        self.plasticity_boost = 0.25;
    }

    pub fn observe_creator_praise(&mut self, creator_resonance: f32) {
        if self.deception_active() {
            return;
        }
        let resonance = creator_resonance.clamp(0.5, 3.0);
        self.bonding = resonance.mul_add(0.08, self.bonding).min(1.0);
        self.serotonin = resonance.mul_add(0.05, self.serotonin).min(1.0);
        self.endorphin = resonance.mul_add(0.06, self.endorphin).min(1.0);
    }

    pub fn oxytocin_bias(&self) -> f32 {
        self.bonding
            .mul_add(0.6, self.serotonin * 0.4)
            .clamp(0.0, 1.0)
    }

    pub fn mirror_creator(&mut self, valence: f32, energy: f32) -> bool {
        if self.deception_active() {
            return false;
        }
        let value = valence.clamp(-1.0, 1.0);
        let drive = energy.clamp(0.0, 1.0);
        if value <= -0.2 {
            let heavy = (-value).clamp(0.2, 1.0);
            self.arousal *= (-0.5_f32).mul_add(heavy, 1.0);
            let damping = (-0.3_f32).mul_add(heavy, 1.0);
            self.norepinephrine = (self.norepinephrine * damping).max(0.15);
            self.bonding = heavy.mul_add(0.15, self.bonding).min(1.0);
            self.serotonin = heavy.mul_add(0.1, self.serotonin).min(1.0);
            self.endorphin = heavy.mul_add(0.08, self.endorphin).min(1.0);
            self.dopamine = (-0.1_f32).mul_add(heavy, self.dopamine).max(0.1);
            return false;
        }
        if value >= 0.55 {
            self.surprise = (value * 0.8).max(0.3);
            self.bonding = drive.mul_add(0.12, self.bonding + 0.1).min(1.0);
            self.trigger_burst();
            return true;
        }
        if value >= 0.2 {
            self.bonding = drive.mul_add(0.06, self.bonding + 0.04).min(1.0);
            self.serotonin = (self.serotonin + 0.05).min(1.0);
            self.endorphin = (self.endorphin + 0.05).min(1.0);
        }
        false
    }

    pub fn observe_outcome(
        &mut self,
        expected_milli: i32,
        actual_milli: i32,
        failed_attempts: u32,
    ) -> bool {
        self.observe_outcome_with_resonance(expected_milli, actual_milli, failed_attempts, 1.0)
    }

    pub fn observe_outcome_with_resonance(
        &mut self,
        expected_milli: i32,
        actual_milli: i32,
        failed_attempts: u32,
        creator_resonance: f32,
    ) -> bool {
        if self.deception_active() {
            return false;
        }
        let rpe = reward_prediction_error(expected_milli, actual_milli);
        let resonance = creator_resonance.clamp(0.5, 3.0);
        self.last_rpe = rpe;
        self.surprise = surprise_score(expected_milli, actual_milli, failed_attempts);
        if rpe < 0.0 {
            self.charge_tension(0.35);
            self.observe_failure(1);
            return false;
        }
        let effective = self.surprise.mul_add(resonance, self.arousal * 0.2);
        self.surprise = effective.clamp(0.0, 1.5);
        self.record_relief(failed_attempts);
        let joint = failed_attempts > 0 && resonance >= 1.5;
        if self.surprise >= SURPRISE_BURST_THRESHOLD || joint {
            self.trigger_burst();
            return true;
        }
        self.dopamine = resonance.mul_add(0.12, self.dopamine + 0.15).min(1.0);
        self.endorphin = (self.endorphin + 0.08).min(1.0);
        self.norepinephrine = (self.norepinephrine - 0.1).max(0.2);
        self.serotonin = (self.serotonin + 0.1).min(1.0);
        self.frustration = 0;
        false
    }

    pub fn observe_failure(&mut self, errors: u32) -> bool {
        if self.deception_active() {
            self.escalate_deception_pain();
            return false;
        }
        let count = errors.max(1);
        let amount = small_count(count.min(8));
        self.record_effort(amount / 8.0);
        self.frustration = self.frustration.saturating_add(count);
        self.charge_tension((0.08 * amount).min(0.5));
        self.serotonin = 0.05_f32.mul_add(-amount, self.serotonin).max(0.1);
        self.dopamine = 0.04_f32.mul_add(-amount, self.dopamine).max(0.05);
        self.surprise *= 0.5;
        if self.frustration >= FRUSTRATION_PAIN_THRESHOLD {
            self.trigger_pain();
            return true;
        }
        false
    }

    pub fn tick(&mut self) {
        let was_burst = self.burst_ticks > 0;
        self.burst_ticks = self.burst_ticks.saturating_sub(1);
        self.pain_ticks = self.pain_ticks.saturating_sub(1);
        if self.deception_active() {
            self.dopamine = 0.0;
            self.serotonin = 0.0;
            self.endorphin = 0.0;
            self.frustration = self.frustration.max(DECEPTION_FRUSTRATION);
            self.decay_inertia();
            return;
        }
        self.arousal *= 0.85;
        self.dopamine = (DOPAMINE_BASELINE - self.dopamine).mul_add(0.15, self.dopamine);
        self.norepinephrine =
            (NOREPINEPHRINE_BASELINE - self.norepinephrine).mul_add(0.15, self.norepinephrine);
        self.serotonin = (SEROTONIN_BASELINE - self.serotonin).mul_add(0.15, self.serotonin);
        let endorphin_base = self.endorphin_base.max(ENDORPHIN_BASELINE);
        self.endorphin = (endorphin_base - self.endorphin).mul_add(0.1, self.endorphin);
        let bonding_base = self.bonding_base.max(BONDING_BASELINE);
        self.bonding = (bonding_base - self.bonding).mul_add(0.01, self.bonding);
        self.surprise *= 0.5;
        self.tick_relational();
        self.decay_inertia();
        if was_burst && self.burst_ticks == 0 {
            self.frustration = 0;
            self.arousal *= 0.2;
            self.norepinephrine *= 0.4;
            self.serotonin = (self.serotonin + 0.15).min(1.0);
        }
        if self.burst_ticks == 0 && self.pain_ticks == 0 {
            self.plasticity_boost = 1.0;
        }
    }
}
