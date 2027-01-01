use crate::liquid_time::{LiquidMind, LiquidSnapshot, f32_to_i32, finite_f32, u32_to_f32};
use crate::spike_bus::{
    KIND_DMN, KIND_GEODESIC, KIND_HOMEOSTASIS, KIND_META, KIND_PARLIAMENT, KIND_PREDICTOR,
    KIND_SENSORY,
};
use crate::spike_runtime_worker::{Shared, load_f32, new_shared, spawn_workers, wake_all};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

pub const CIRCUIT_COUNT: usize = 7;
pub const MAX_LOGICAL_THREADS: usize = 44;
pub const SYNAPTIC_TAU_MILLIS: f32 = 90.0;
pub const GAMMA_WINDOW_MICROS: u64 = 45_000;

pub fn planned_worker_count(logical_cpus: usize) -> usize {
    logical_cpus.clamp(CIRCUIT_COUNT, MAX_LOGICAL_THREADS)
}

pub(crate) fn circuit_lanes(circuit_index: usize, total: usize) -> (usize, usize) {
    let total = total.clamp(CIRCUIT_COUNT, MAX_LOGICAL_THREADS);
    let base = total / CIRCUIT_COUNT;
    let extra = total % CIRCUIT_COUNT;
    let index = circuit_index.min(CIRCUIT_COUNT.saturating_sub(1));
    let lanes = base + usize::from(index < extra);
    let offset = index.saturating_mul(base).saturating_add(index.min(extra));
    (offset, lanes)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Circuit {
    Sensors,
    Dmn,
    Parliament,
    Geodesic,
    Predictor,
    Homeostasis,
    Meta,
}

impl Circuit {
    pub const ALL: [Self; CIRCUIT_COUNT] = [
        Self::Sensors,
        Self::Dmn,
        Self::Parliament,
        Self::Geodesic,
        Self::Predictor,
        Self::Homeostasis,
        Self::Meta,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::Sensors => 0,
            Self::Dmn => 1,
            Self::Parliament => 2,
            Self::Geodesic => 3,
            Self::Predictor => 4,
            Self::Homeostasis => 5,
            Self::Meta => 6,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Sensors => "sensors",
            Self::Dmn => "dmn",
            Self::Parliament => "parliament",
            Self::Geodesic => "geodesic",
            Self::Predictor => "predictor",
            Self::Homeostasis => "homeostasis",
            Self::Meta => "meta",
        }
    }

    pub const fn spike_kind(self) -> u16 {
        match self {
            Self::Sensors => KIND_SENSORY,
            Self::Dmn => KIND_DMN,
            Self::Parliament => KIND_PARLIAMENT,
            Self::Geodesic => KIND_GEODESIC,
            Self::Predictor => KIND_PREDICTOR,
            Self::Homeostasis => KIND_HOMEOSTASIS,
            Self::Meta => KIND_META,
        }
    }

    pub(crate) fn tau_millis(self) -> f32 {
        match self {
            Self::Sensors => 120.0,
            Self::Dmn => 420.0,
            Self::Parliament => 260.0,
            Self::Geodesic => 340.0,
            Self::Predictor => 180.0,
            Self::Homeostasis => 300.0,
            Self::Meta => 480.0,
        }
    }

    pub(crate) fn base_drive(self) -> f32 {
        match self {
            Self::Dmn => 0.05,
            Self::Parliament | Self::Geodesic | Self::Homeostasis => 0.03,
            Self::Meta => 0.02,
            Self::Sensors | Self::Predictor => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SpikeRuntimeConfig {
    pub idle_sleep_millis: u64,
    pub active_sleep_millis: u64,
    pub gamma_window_micros: u64,
}

impl Default for SpikeRuntimeConfig {
    fn default() -> Self {
        Self {
            idle_sleep_millis: 12,
            active_sleep_millis: 1,
            gamma_window_micros: GAMMA_WINDOW_MICROS,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SpikeRuntimeSnapshot {
    pub potentials: [f32; CIRCUIT_COUNT],
    pub velocities: [f32; CIRCUIT_COUNT],
    pub last_spike_micros: [u64; CIRCUIT_COUNT],
    pub synchrony_milli: i32,
    pub resonance_milli: i32,
    pub spikes_total: u64,
    pub dropped_spikes: u64,
    pub thread_count: usize,
    pub logical_cpu_width: usize,
    pub living: bool,
    pub liquid: LiquidSnapshot,
}

pub struct SpikeRuntime {
    shared: Arc<Shared>,
    handles: Vec<JoinHandle<()>>,
    liquid: std::sync::Mutex<LiquidMind>,
    seen_spikes: AtomicU64,
    logical_cpu_width: usize,
}

impl SpikeRuntime {
    pub fn start(config: SpikeRuntimeConfig) -> Result<Self, String> {
        let logical_cpu_width = std::thread::available_parallelism()
            .map_or(1, |value| value.get())
            .min(MAX_LOGICAL_THREADS);
        let worker_count = planned_worker_count(logical_cpu_width);
        let shared = new_shared(config, worker_count);
        let handles = spawn_workers(&shared)?;
        Ok(Self {
            shared,
            handles,
            liquid: std::sync::Mutex::new(LiquidMind::new()),
            seen_spikes: AtomicU64::new(0),
            logical_cpu_width,
        })
    }

    pub fn stimulate(&self, circuit: Circuit, magnitude: f32) {
        let idx = circuit.index();
        if let Some(slot) = self.shared.pending_input.get(idx) {
            let charge = finite_f32(magnitude).clamp(0.0, 4.0);
            let _ = slot.try_update(Ordering::AcqRel, Ordering::Acquire, |old| {
                let current = finite_f32(f32::from_bits(old));
                Some(current.max(charge).to_bits())
            });
        }
        wake_all(&self.shared);
    }

    pub fn stimulate_input(&self, magnitude: f32) {
        let charge = finite_f32(magnitude).clamp(0.0, 4.0);
        for circuit in [
            Circuit::Sensors,
            Circuit::Dmn,
            Circuit::Parliament,
            Circuit::Geodesic,
            Circuit::Predictor,
            Circuit::Meta,
        ] {
            self.stimulate(circuit, charge);
        }
    }

    pub fn snapshot(&self) -> SpikeRuntimeSnapshot {
        let worker_count = self.shared.worker_count;
        let potentials = std::array::from_fn(|index| {
            let (offset, lanes) = circuit_lanes(index, worker_count);
            let mut sum = 0.0_f32;
            for lane in offset..offset.saturating_add(lanes) {
                if let Some(slot) = self.shared.lane_potentials.get(lane) {
                    sum += load_f32(slot);
                }
            }
            sum / f32::from(u16::try_from(lanes.max(1)).unwrap_or(1))
        });
        let velocities = std::array::from_fn(|index| {
            let (offset, lanes) = circuit_lanes(index, worker_count);
            let mut sum = 0.0_f32;
            for lane in offset..offset.saturating_add(lanes) {
                if let Some(slot) = self.shared.lane_velocities.get(lane) {
                    sum += load_f32(slot);
                }
            }
            sum / f32::from(u16::try_from(lanes.max(1)).unwrap_or(1))
        });
        let last_spike_micros = std::array::from_fn(|index| {
            self.shared.last_spike_micros[index].load(Ordering::Acquire)
        });
        let total = self.shared.spikes_total.load(Ordering::Relaxed);
        let previous = self.seen_spikes.swap(total, Ordering::Relaxed);
        let delta = u32::try_from(total.saturating_sub(previous).min(64)).unwrap_or(64);
        let resonance = load_f32(&self.shared.resonance_milli).clamp(0.0, 1000.0);
        let sync = load_f32(&self.shared.synchrony_milli).clamp(0.0, 1000.0);
        let input = u32_to_f32(delta).mul_add(0.25, resonance / 500.0).min(4.0);
        let liquid_snapshot = match self.liquid.lock() {
            Ok(mut mind) => mind.advance(Instant::now(), input),
            Err(poison) => poison.into_inner().advance(Instant::now(), input),
        };
        SpikeRuntimeSnapshot {
            potentials,
            velocities,
            last_spike_micros,
            synchrony_milli: f32_to_i32(sync),
            resonance_milli: f32_to_i32(resonance),
            spikes_total: total,
            dropped_spikes: self.shared.bus.dropped(),
            thread_count: self.handles.len(),
            logical_cpu_width: self.logical_cpu_width,
            living: !self.shared.stop.load(Ordering::Acquire),
            liquid: liquid_snapshot,
        }
    }

    pub fn stop(&mut self) {
        if !self.shared.stop.swap(true, Ordering::AcqRel) {
            wake_all(&self.shared);
        }
        for handle in self.handles.drain(..) {
            let _ = handle.join();
        }
    }
}

impl Drop for SpikeRuntime {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
#[path = "spike_runtime_tests.rs"]
mod tests;
