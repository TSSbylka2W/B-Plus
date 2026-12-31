use crate::neuromod::NeuromodulatorState;
use crate::neuromodulation::NeuromodState;

impl NeuromodulatorState {
    pub fn v_thresh_scale(&self) -> f32 {
        let mut scale = 1.0 - (self.dopamine - 0.5).mul_add(0.5, self.norepinephrine * 0.08);
        scale = (-0.12_f32).mul_add(self.arousal, scale);
        if self.burst_ticks > 0 {
            scale -= 0.25;
        }
        if self.pain_ticks > 0 || self.deception_pain > 0.0 {
            scale += 0.55;
        }
        scale.clamp(0.4, 1.8)
    }

    pub fn apply_threshold(&self, base_threshold: f32) -> f32 {
        (base_threshold * self.v_thresh_scale()).max(0.05)
    }

    pub fn stdp_gain(&self) -> f32 {
        if self.is_pain() {
            return 0.15;
        }
        if self.burst_ticks > 0 {
            return (1.2 + self.plasticity_boost + self.surprise).min(5.0);
        }
        self.surprise
            .mul_add(0.5, self.dopamine.mul_add(0.8, 0.4))
            .clamp(0.2, 1.8)
    }

    pub fn stdp_learning_rate_milli(&self, base_milli: i32) -> i32 {
        if self.is_pain() {
            return base_milli / 4;
        }
        if self.is_burst() {
            return base_milli.saturating_mul(4).clamp(-2000, 2000);
        }
        if self.dopamine >= 0.75 {
            return base_milli.saturating_mul(2).clamp(-2000, 2000);
        }
        base_milli
    }

    pub fn sync_legacy(&self, legacy: &mut NeuromodState) {
        legacy.curiosity = self.surprise.max(self.dopamine * 0.25).clamp(0.0, 1.0);
        legacy.rpe = self.last_rpe;
        legacy.search_temperature = (self.norepinephrine.mul_add(0.6, 0.7) + self.surprise)
            .clamp(0.05, 4.0);
    }
}

impl NeuromodulatorState {
    pub fn record_effort(&mut self, amount: f32) {
        let gain = amount.clamp(0.0, 1.0).mul_add(0.25, 0.05);
        self.effort_memory = (self.effort_memory + gain).clamp(0.0, 1.0);
        self.relief *= 0.5;
    }

    pub fn record_relief(&mut self, failed_attempts: u32) {
        let attempts = f32::from(u16::try_from(failed_attempts.min(16)).unwrap_or(0)) / 16.0;
        let surge = self
            .effort_memory
            .mul_add(0.75, attempts * 0.25)
            .clamp(0.0, 1.0);
        self.relief = self.relief.max(surge);
        if self.relief > 0.2 {
            self.dopamine = self.relief.mul_add(0.35, self.dopamine).min(1.0);
            self.endorphin = self.relief.mul_add(0.3, self.endorphin).min(1.0);
            self.serotonin = self.relief.mul_add(0.15, self.serotonin).min(1.0);
            self.plasticity_boost = self
                .plasticity_boost
                .max(self.relief.mul_add(2.0, 1.0));
        }
        self.effort_memory *= 0.55;
    }

    pub fn decay_inertia(&mut self) {
        self.effort_memory *= 0.97;
        self.relief *= 0.85;
        if self.effort_memory < 0.002 {
            self.effort_memory = 0.0;
        }
        if self.relief < 0.002 {
            self.relief = 0.0;
        }
    }

    pub fn effort_charge(&self) -> f32 {
        self.effort_memory.clamp(0.0, 1.0)
    }

    pub fn relief_charge(&self) -> f32 {
        self.relief.clamp(0.0, 1.0)
    }
}
