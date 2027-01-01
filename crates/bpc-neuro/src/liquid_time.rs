use std::time::Instant;

pub const DEFAULT_TAU_MILLIS: f32 = 220.0;
pub const DEFAULT_REST: f32 = 0.08;
pub const DEFAULT_THRESHOLD: f32 = 1.0;
pub const MAX_DT_MILLIS: f32 = 60_000.0;

pub fn finite_f32(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

pub fn u32_to_f32(value: u32) -> f32 {
    value.to_string().parse::<f32>().unwrap_or(0.0)
}

pub fn f32_to_i32(value: f32) -> i32 {
    let clean = finite_f32(value).clamp(-2_000_000.0, 2_000_000.0);
    format!("{clean:.0}").parse::<i32>().unwrap_or(0)
}

pub fn f32_to_milli_unit(value: f32) -> i32 {
    f32_to_i32(finite_f32(value) * 1000.0)
}

#[derive(Clone, Debug)]
pub struct LiquidClock {
    last: Instant,
}

impl Default for LiquidClock {
    fn default() -> Self {
        Self::new()
    }
}

impl LiquidClock {
    pub fn new() -> Self {
        Self {
            last: Instant::now(),
        }
    }

    pub fn at(now: Instant) -> Self {
        Self { last: now }
    }

    pub fn advance(&mut self, now: Instant) -> f32 {
        let micros = now.saturating_duration_since(self.last).as_micros();
        self.last = now;
        let bounded = u64::try_from(micros.min(60_000_000)).unwrap_or(60_000_000);
        let as_u32 = u32::try_from(bounded).unwrap_or(60_000_000);
        u32_to_f32(as_u32) / 1000.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquidNeuron {
    pub potential: f32,
    pub velocity: f32,
    pub tau_millis: f32,
    pub rest: f32,
    pub threshold: f32,
    pub spikes: u64,
}

impl Default for LiquidNeuron {
    fn default() -> Self {
        Self::new(DEFAULT_TAU_MILLIS)
    }
}

impl LiquidNeuron {
    pub fn new(tau_millis: f32) -> Self {
        let tau = finite_f32(tau_millis).max(1.0);
        Self {
            potential: DEFAULT_REST,
            velocity: 0.0,
            tau_millis: tau,
            rest: DEFAULT_REST,
            threshold: DEFAULT_THRESHOLD,
            spikes: 0,
        }
    }

    pub fn with_params(tau_millis: f32, rest: f32, threshold: f32) -> Self {
        let mut neuron = Self::new(tau_millis);
        neuron.rest = finite_f32(rest).clamp(0.0, 0.95);
        neuron.threshold = finite_f32(threshold).max(neuron.rest + 0.05);
        neuron.potential = neuron.rest;
        neuron
    }

    pub fn integrate(&mut self, dt_millis: f32, input: f32) -> Option<f32> {
        let dt = finite_f32(dt_millis).clamp(0.0, MAX_DT_MILLIS);
        let drive = finite_f32(input).clamp(-4.0, 8.0);
        let decay = (-dt / self.tau_millis.max(1.0)).exp();
        let before = self.potential;
        let target = self.rest + drive;
        let next = (before - target).mul_add(decay, target);
        self.velocity = if dt > 0.001 {
            (next - before) / dt
        } else {
            0.0
        };
        self.potential = next;
        if next >= self.threshold {
            let amplitude = next - self.rest;
            self.potential = self.rest;
            self.velocity = 0.0;
            self.spikes = self.spikes.saturating_add(1);
            Some(amplitude)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LiquidSnapshot {
    pub dt_millis: f32,
    pub phase_milli: i32,
    pub phase_velocity_milli: i32,
    pub emotion_milli: i32,
    pub arousal_milli: i32,
    pub impulses: u64,
}

#[derive(Clone, Debug)]
pub struct LiquidMind {
    clock: LiquidClock,
    phase: f32,
    phase_velocity: f32,
    emotion: f32,
    emotion_velocity: f32,
    arousal: f32,
    impulses: u64,
}

impl Default for LiquidMind {
    fn default() -> Self {
        Self::new()
    }
}

impl LiquidMind {
    pub fn new() -> Self {
        Self {
            clock: LiquidClock::new(),
            phase: 0.0,
            phase_velocity: 0.0,
            emotion: 0.0,
            emotion_velocity: 0.0,
            arousal: 0.25,
            impulses: 0,
        }
    }

    pub fn at(now: Instant) -> Self {
        let mut mind = Self::new();
        mind.clock = LiquidClock::at(now);
        mind
    }

    pub fn advance(&mut self, now: Instant, input: f32) -> LiquidSnapshot {
        let dt = self.clock.advance(now);
        let impulse = finite_f32(input).clamp(0.0, 4.0);
        if impulse > 0.001 {
            self.impulses = self.impulses.saturating_add(1);
        }
        let decay = (-dt / 320.0).exp();
        let drive = impulse * dt * 0.0016;
        self.phase_velocity = (self.phase_velocity + drive) * decay;
        self.phase += self.phase_velocity * dt / 1000.0;
        if self.phase >= 1.0 || self.phase < 0.0 {
            self.phase -= self.phase.floor();
        }
        let emotion_drive = impulse * dt * 0.0024;
        self.emotion_velocity = (self.emotion_velocity + emotion_drive) * decay;
        self.emotion = (self.emotion + self.emotion_velocity * dt / 1000.0).clamp(0.0, 1.5);
        let target = impulse.mul_add(0.22, 0.18).min(1.0);
        self.arousal = target
            .mul_add(1.0 - decay, self.arousal * decay)
            .clamp(0.0, 1.0);
        LiquidSnapshot {
            dt_millis: dt,
            phase_milli: f32_to_milli_unit(self.phase),
            phase_velocity_milli: f32_to_milli_unit(self.phase_velocity * 100.0),
            emotion_milli: f32_to_milli_unit(self.emotion),
            arousal_milli: f32_to_milli_unit(self.arousal),
            impulses: self.impulses,
        }
    }

    pub fn phase(&self) -> f32 {
        self.phase
    }

    pub fn snapshot(&self) -> LiquidSnapshot {
        LiquidSnapshot {
            dt_millis: 0.0,
            phase_milli: f32_to_milli_unit(self.phase),
            phase_velocity_milli: f32_to_milli_unit(self.phase_velocity * 100.0),
            emotion_milli: f32_to_milli_unit(self.emotion),
            arousal_milli: f32_to_milli_unit(self.arousal),
            impulses: self.impulses,
        }
    }
}

#[cfg(test)]
#[path = "liquid_time_tests.rs"]
mod tests;
