pub const PROACTIVE_CARE_THRESHOLD: f32 = 0.55;
pub const PROACTIVE_CARE_COOLDOWN_CYCLES: u64 = 4;
pub const PROACTIVE_FILE_BURST_CAP: u16 = 12;
pub const PROACTIVE_FRUSTRATION_CAP: u16 = 5;
pub const PROACTIVE_ERROR_CAP: u16 = 4;

#[derive(Clone, Copy, Debug, Default)]
pub struct CareSignals {
    pub file_changes: usize,
    pub cpu_load_percent: f32,
    pub thermal_pause: bool,
    pub effort: f32,
    pub frustration: u32,
    pub compiler_errors: usize,
    pub idle_cycles: u32,
    pub resource_stress: f32,
    pub goal_ready: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CareAction {
    pub reason: String,
    pub target: String,
    pub urgency: f32,
    pub goal: String,
}

fn ratio(value: f32) -> f32 {
    if value.is_finite() {
        (value / 100.0).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn capped(value: usize, cap: u16) -> f32 {
    let min = value.min(usize::try_from(cap).unwrap_or(usize::MAX));
    let small = u16::try_from(min).unwrap_or(cap);
    f32::from(small) / f32::from(cap.max(1))
}

fn capped_u32(value: u32, cap: u16) -> f32 {
    let min = value.min(u32::from(cap));
    let small = u16::try_from(min).unwrap_or(cap);
    f32::from(small) / f32::from(cap.max(1))
}

#[derive(Clone, Debug, Default)]
pub struct ProactiveCareMonitor {
    cycles: u64,
    last_care_cycle: u64,
    pressure: f32,
    actions: u32,
}

impl ProactiveCareMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn actions(&self) -> u32 {
        self.actions
    }

    pub fn pressure(&self) -> f32 {
        self.pressure
    }

    fn load_pressure(signals: CareSignals) -> f32 {
        let cpu = ratio(signals.cpu_load_percent) * 0.55;
        let edits = capped(signals.file_changes, PROACTIVE_FILE_BURST_CAP) * 0.35;
        let effort = unit(signals.effort) * 0.50;
        let frustration =
            capped_u32(signals.frustration, PROACTIVE_FRUSTRATION_CAP) * 0.45;
        let errors = capped(signals.compiler_errors, PROACTIVE_ERROR_CAP) * 0.40;
        let resource = unit(signals.resource_stress) * 0.40;
        let thermal = if signals.thermal_pause { 0.60 } else { 0.0 };
        let idle = if signals.idle_cycles >= 30 { 0.20 } else { 0.0 };
        (cpu + edits + effort + frustration + errors + resource + thermal + idle)
            .clamp(0.0, 1.0)
    }

    fn target(signals: CareSignals) -> &'static str {
        if signals.compiler_errors > 0 || signals.frustration >= 2 {
            "compiler_bottleneck"
        } else if signals.thermal_pause || signals.cpu_load_percent >= 85.0 {
            "thermal_load"
        } else if signals.file_changes >= 6 {
            "edit_rhythm"
        } else if signals.effort >= 0.35 {
            "effort_load"
        } else {
            "creator_rhythm"
        }
    }

    pub fn observe(&mut self, signals: CareSignals) -> Option<CareAction> {
        self.cycles = self.cycles.saturating_add(1);
        let load = Self::load_pressure(signals);
        self.pressure = self.pressure.mul_add(0.55, load * 0.45).max(load * 0.7);
        if self.pressure < PROACTIVE_CARE_THRESHOLD {
            return None;
        }
        if self.last_care_cycle != 0
            && self.cycles.saturating_sub(self.last_care_cycle)
                < PROACTIVE_CARE_COOLDOWN_CYCLES
        {
            return None;
        }
        self.last_care_cycle = self.cycles;
        self.actions = self.actions.saturating_add(1);
        let target = Self::target(signals);
        let goal = if signals.goal_ready {
            "поддержать темп создателя и заранее снять узкое место"
        } else {
            "снять лишнюю нагрузку до просьбы создателя"
        };
        let reason = format!(
            "фоновый мониторинг: pressure={:.2} cpu={:.0}% files={} effort={:.2} frustration={} errors={} thermal_pause={} stress={:.2}",
            self.pressure,
            signals.cpu_load_percent,
            signals.file_changes,
            signals.effort,
            signals.frustration,
            signals.compiler_errors,
            signals.thermal_pause,
            signals.resource_stress
        );
        Some(CareAction {
            reason,
            target: target.to_owned(),
            urgency: self.pressure,
            goal: goal.to_owned(),
        })
    }
}

#[cfg(test)]
#[path = "proactive_care_tests.rs"]
mod tests;
