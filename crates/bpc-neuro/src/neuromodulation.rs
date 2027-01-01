pub const BASE_TEMPERATURE: f32 = 0.7;
pub const CURIOSITY_STDP_THRESHOLD: f32 = 0.15;
pub const RPE_STDP_THRESHOLD: f32 = 0.01;

#[derive(Clone, Copy, Debug)]
pub struct NeuromodState {
    pub curiosity: f32,
    pub rpe: f32,
    pub search_temperature: f32,
    pub stdp_decisions: u64,
    pub stdp_applied: u64,
}

impl Default for NeuromodState {
    fn default() -> Self {
        Self {
            curiosity: 0.0,
            rpe: 0.0,
            search_temperature: BASE_TEMPERATURE,
            stdp_decisions: 0,
            stdp_applied: 0,
        }
    }
}

impl NeuromodState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observe_curiosity(&mut self, familiarity: f32, plateau: bool) -> f32 {
        let info_gain = (1.0 - familiarity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
        let plateau_bonus = if plateau { 0.25 } else { 0.0 };
        let signal = (info_gain + plateau_bonus).min(1.0);
        self.curiosity = self.curiosity.mul_add(0.7, signal * 0.3);
        self.search_temperature = self.curiosity.mul_add(1.3, BASE_TEMPERATURE);
        self.curiosity
    }

    pub fn observe_reward(&mut self, expected_milli: i32, actual_milli: i32) -> f32 {
        let delta_milli = actual_milli
            .saturating_sub(expected_milli)
            .clamp(-1000, 1000);
        let delta = f32::from(i16::try_from(delta_milli).unwrap_or(0)) / 1000.0;
        let clipped = delta.clamp(-1.0, 1.0);
        self.rpe = clipped.mul_add(0.5, self.rpe * 0.5);
        self.rpe
    }

    pub fn should_update_stdp(&self) -> bool {
        self.curiosity >= CURIOSITY_STDP_THRESHOLD || self.rpe.abs() >= RPE_STDP_THRESHOLD
    }

    pub fn gate_stdp(&mut self) -> bool {
        self.stdp_decisions = self.stdp_decisions.saturating_add(1);
        let allowed = self.should_update_stdp();
        if allowed {
            self.stdp_applied = self.stdp_applied.saturating_add(1);
        }
        allowed
    }

    pub fn temperature_for(&self, base: f32) -> f32 {
        self.curiosity.mul_add(1.3, base).clamp(0.05, 4.0)
    }
}

pub fn reward_prediction_error(expected_milli: i32, actual_milli: i32) -> f32 {
    let delta_milli = actual_milli
        .saturating_sub(expected_milli)
        .clamp(-1000, 1000);
    (f32::from(i16::try_from(delta_milli).unwrap_or(0)) / 1000.0).clamp(-1.0, 1.0)
}

pub fn information_gain(familiarity: f32, plateau: bool) -> f32 {
    let base = (1.0 - familiarity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if plateau {
        (base + 0.25).min(1.0)
    } else {
        base
    }
}
