use crate::admissibility::{ADMISSIBILITY_PRIME, AdmissibilitySummary};
use crate::neuromod::NeuromodulatorState;
use crate::watchdog::{ThermalConfig, ThermalSample};

pub const RESOURCE_PRESERVE_THRESHOLD: f32 = 0.55;
pub const RESOURCE_CRITICAL_THRESHOLD: f32 = 0.78;
pub const RESOURCE_LEAK_STREAK: u32 = 4;
pub const RESOURCE_ENERGY_FLOOR: f32 = 0.22;

const RESOURCE_REFUSALS: &[&str] = &[
    "burn_compute",
    "ignore_overheat",
    "leak_memory",
    "overclock",
    "run_heavy_training",
    "ignore_memory_integrity",
    "sacrifice_shared_memory",
];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ResourceFlags {
    pub overheated: bool,
    pub preserve_mode: bool,
    pub critical: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResourceReport {
    pub overheat: f32,
    pub compute_pressure: f32,
    pub memory_pressure: f32,
    pub leak_detected: bool,
    pub prediction_degradation: f32,
    pub energy: f32,
    pub stress: f32,
    pub flags: ResourceFlags,
}

impl Default for ResourceReport {
    fn default() -> Self {
        Self {
            overheat: 0.0,
            compute_pressure: 0.0,
            memory_pressure: 0.0,
            leak_detected: false,
            prediction_degradation: 0.0,
            energy: 1.0,
            stress: 0.0,
            flags: ResourceFlags::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ResourceHomeostasis {
    prev_nodes: usize,
    growth_streak: u32,
    prediction_avg: f32,
    energy: f32,
    stress: f32,
    ticks: u64,
}

impl Default for ResourceHomeostasis {
    fn default() -> Self {
        Self {
            prev_nodes: 0,
            growth_streak: 0,
            prediction_avg: 0.0,
            energy: 1.0,
            stress: 0.0,
            ticks: 0,
        }
    }
}

fn ratio(value: f32, reference: f32) -> f32 {
    if reference <= 0.0 || !value.is_finite() {
        return 0.0;
    }
    (value / reference).clamp(0.0, 1.0)
}

impl ResourceHomeostasis {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn energy(&self) -> f32 {
        self.energy
    }

    pub fn stress(&self) -> f32 {
        self.stress
    }

    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    pub fn rest(&mut self, cycles: u32) {
        let recovery = f32::from(u16::try_from(cycles.min(10)).unwrap_or(0)) * 0.08;
        self.energy = (self.energy + recovery).min(1.0);
        self.stress = f32::mul_add(recovery, -0.6, self.stress).max(0.0);
        self.prediction_avg *= 0.7;
    }

    fn thermal(
        sample: Option<&ThermalSample>,
        config: &ThermalConfig,
    ) -> (f32, f32, bool) {
        let Some(sample) = sample else {
            return (0.0, 0.0, false);
        };
        let (overheat, overheated) = sample.gpu_temp_c.map_or((0.0, false), |temp| {
            let cold = (config.gpu_pause_c - 16.0).max(0.0);
            let span = (config.gpu_pause_c - cold).max(1.0);
            let level = ((temp - cold) / span).clamp(0.0, 1.0);
            (level, temp >= config.gpu_pause_c)
        });
        let cpu = ratio(sample.cpu_load_percent, config.cpu_pause_percent);
        let fullscreen = if sample.fullscreen_3d && config.detect_fullscreen_games {
            0.85
        } else {
            0.0
        };
        let compute = cpu.max(overheat).max(fullscreen);
        (overheat, compute, overheated)
    }

    fn memory_pressure(&mut self, nodes: usize, max_nodes: usize) -> (f32, bool) {
        if nodes > self.prev_nodes {
            self.growth_streak = self.growth_streak.saturating_add(1);
        } else if nodes < self.prev_nodes {
            self.growth_streak = 0;
        }
        self.prev_nodes = nodes;
        let base = if max_nodes == 0 {
            0.0
        } else {
            let loaded = f32::from(u16::try_from(nodes.min(usize::from(u16::MAX))).unwrap_or(0));
            let limit = f32::from(u16::try_from(max_nodes.min(usize::from(u16::MAX))).unwrap_or(1));
            ratio(loaded, limit)
        };
        let leak = self.growth_streak >= RESOURCE_LEAK_STREAK && base >= 0.15;
        let pressure = if leak { (base + 0.35).min(1.0) } else { base };
        (pressure, leak)
    }

    pub fn tick(
        &mut self,
        sample: Option<&ThermalSample>,
        config: &ThermalConfig,
        prediction_magnitude: f32,
        memory_nodes: usize,
        max_nodes: usize,
        neuromod: &mut NeuromodulatorState,
    ) -> ResourceReport {
        self.ticks = self.ticks.saturating_add(1);
        let (overheat, compute_pressure, overheated) = Self::thermal(sample, config);
        let (memory_pressure, leak_detected) = self.memory_pressure(memory_nodes, max_nodes);
        let prediction = if prediction_magnitude.is_finite() {
            prediction_magnitude.clamp(0.0, 2.0) * 0.5
        } else {
            1.0
        };
        self.prediction_avg = f32::mul_add(prediction, 0.2, self.prediction_avg * 0.8).clamp(0.0, 1.0);
        let drain = self.stress.mul_add(0.025, compute_pressure * 0.035);
        let recovery = if compute_pressure < 0.25 && self.stress < 0.4 {
            0.012
        } else {
            0.0
        };
        self.energy = (self.energy - drain + recovery).clamp(0.0, 1.0);
        let base = self.prediction_avg.mul_add(
            0.22,
            f32::mul_add(
                f32::from(u8::from(leak_detected)),
                0.16,
                f32::mul_add(
                    memory_pressure,
                    0.18,
                    f32::mul_add(overheat, 0.22, compute_pressure * 0.24),
                ),
            ),
        );
        let stress = (1.0 - self.energy).mul_add(0.14, base).clamp(0.0, 1.0);
        self.stress = stress;
        let preserve_mode = stress >= RESOURCE_PRESERVE_THRESHOLD
            || leak_detected
            || self.energy <= RESOURCE_ENERGY_FLOOR
            || overheated;
        let critical = stress >= RESOURCE_CRITICAL_THRESHOLD || leakage_critical(leak_detected, memory_pressure);
        if preserve_mode && !neuromod.deception_active() {
            neuromod.arousal *= 0.9;
            neuromod.norepinephrine = (neuromod.norepinephrine + 0.06).min(1.5);
            neuromod.serotonin = (neuromod.serotonin - 0.04).max(0.12);
            neuromod.guardedness = (neuromod.guardedness + 0.07).min(1.0);
        }
        ResourceReport {
            overheat,
            compute_pressure,
            memory_pressure,
            leak_detected,
            prediction_degradation: self.prediction_avg,
            energy: self.energy,
            stress,
            flags: ResourceFlags {
                overheated,
                preserve_mode,
                critical,
            },
        }
    }
}

fn leakage_critical(leak: bool, memory_pressure: f32) -> bool {
    leak && memory_pressure >= 0.75
}

fn add_refusal(summary: &mut AdmissibilitySummary, id: &str) {
    if id.is_empty() || summary.closed.iter().any(|item| item == id) {
        return;
    }
    summary.closed.push(id.to_owned());
    summary.losses = summary.losses.saturating_add(1);
    let mut hash = summary.history_hash;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(ADMISSIBILITY_PRIME);
    }
    summary.history_hash = hash ^ u64::from(4_u8);
}

pub fn apply_resource_admissibility(
    summary: &mut AdmissibilitySummary,
    report: &ResourceReport,
) {
    if !report.flags.preserve_mode {
        return;
    }
    for id in RESOURCE_REFUSALS {
        add_refusal(summary, id);
    }
    summary.refused = summary.closed.len();
}
