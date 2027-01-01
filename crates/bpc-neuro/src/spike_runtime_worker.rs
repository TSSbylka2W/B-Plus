use crate::liquid_time::{LiquidClock, LiquidNeuron, finite_f32, u32_to_f32};
use crate::spike_bus::{KIND_RESONANCE, Spike, SpikeBus};
use crate::spike_runtime::{
    CIRCUIT_COUNT, Circuit, MAX_LOGICAL_THREADS, SYNAPTIC_TAU_MILLIS, SpikeRuntimeConfig,
    circuit_lanes,
};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub struct Shared {
    pub bus: SpikeBus,
    pub stop: AtomicBool,
    pub epoch: Mutex<u64>,
    pub wake: Condvar,
    pub origin: Instant,
    pub potentials: [AtomicU32; CIRCUIT_COUNT],
    pub velocities: [AtomicU32; CIRCUIT_COUNT],
    pub last_spike_micros: [AtomicU64; CIRCUIT_COUNT],
    pub pending_input: [AtomicU32; CIRCUIT_COUNT],
    pub spikes_per_circuit: [AtomicU64; CIRCUIT_COUNT],
    pub spikes_total: AtomicU64,
    pub synchrony_milli: AtomicU32,
    pub resonance_milli: AtomicU32,
    pub dt_millis_bits: AtomicU32,
    pub drive_charge: [AtomicU32; CIRCUIT_COUNT],
    pub drive_epoch: [AtomicU64; CIRCUIT_COUNT],
    pub fire_pending: [AtomicU32; CIRCUIT_COUNT],
    pub lane_potentials: [AtomicU32; MAX_LOGICAL_THREADS],
    pub lane_velocities: [AtomicU32; MAX_LOGICAL_THREADS],
    pub worker_count: usize,
    pub config: SpikeRuntimeConfig,
}

pub fn new_shared(config: SpikeRuntimeConfig, worker_count: usize) -> Arc<Shared> {
    Arc::new(Shared {
        bus: SpikeBus::new(CIRCUIT_COUNT),
        stop: AtomicBool::new(false),
        epoch: Mutex::new(0),
        wake: Condvar::new(),
        origin: Instant::now(),
        potentials: std::array::from_fn(|_| AtomicU32::new(0)),
        velocities: std::array::from_fn(|_| AtomicU32::new(0)),
        last_spike_micros: std::array::from_fn(|_| AtomicU64::new(0)),
        pending_input: std::array::from_fn(|_| AtomicU32::new(0)),
        spikes_per_circuit: std::array::from_fn(|_| AtomicU64::new(0)),
        spikes_total: AtomicU64::new(0),
        synchrony_milli: AtomicU32::new(0),
        resonance_milli: AtomicU32::new(0),
        dt_millis_bits: AtomicU32::new(0),
        drive_charge: std::array::from_fn(|_| AtomicU32::new(0)),
        drive_epoch: std::array::from_fn(|_| AtomicU64::new(0)),
        fire_pending: std::array::from_fn(|_| AtomicU32::new(0)),
        lane_potentials: std::array::from_fn(|_| AtomicU32::new(0)),
        lane_velocities: std::array::from_fn(|_| AtomicU32::new(0)),
        worker_count: worker_count.clamp(CIRCUIT_COUNT, MAX_LOGICAL_THREADS),
        config,
    })
}

fn lock_epoch(shared: &Shared) -> MutexGuard<'_, u64> {
    match shared.epoch.lock() {
        Ok(guard) => guard,
        Err(poison) => poison.into_inner(),
    }
}

pub fn wake_all(shared: &Shared) {
    let mut epoch = lock_epoch(shared);
    *epoch = epoch.wrapping_add(1);
    drop(epoch);
    shared.wake.notify_all();
}

fn wait_or_sleep(shared: &Shared, timeout: Duration) {
    let guard = lock_epoch(shared);
    let _ = shared.wake.wait_timeout(guard, timeout);
}

fn micros_since(now: Instant, origin: Instant) -> u64 {
    let micros = now.saturating_duration_since(origin).as_micros();
    u64::try_from(micros.min(u128::from(u64::MAX))).unwrap_or(u64::MAX)
}

pub fn store_f32(slot: &AtomicU32, value: f32) {
    slot.store(finite_f32(value).to_bits(), Ordering::Relaxed);
}

pub fn load_f32(slot: &AtomicU32) -> f32 {
    finite_f32(f32::from_bits(slot.load(Ordering::Relaxed)))
}

fn count_active(shared: &Shared, now_micros: u64, window: u64) -> usize {
    let mut count = 0_usize;
    for slot in &shared.last_spike_micros {
        let last = slot.load(Ordering::Acquire);
        if last > 0 && now_micros.saturating_sub(last) <= window {
            count = count.saturating_add(1);
        }
    }
    count
}

fn update_resonance(shared: &Shared, now_micros: u64, window: u64) {
    let active = count_active(shared, now_micros, window);
    let total = u32::try_from(CIRCUIT_COUNT).unwrap_or(1);
    let active_u32 = u32::try_from(active).unwrap_or(total);
    let synchrony = active_u32.saturating_mul(1000) / total.max(1);
    shared.synchrony_milli.store(synchrony, Ordering::Relaxed);
    let previous = load_f32(&shared.resonance_milli);
    let target = if active >= 3 { synchrony } else { 0 };
    let mixed = previous.mul_add(0.55, u32_to_f32(target) * 0.45);
    store_f32(&shared.resonance_milli, mixed);
}

fn decay_resonance(shared: &Shared, dt_millis: f32, now_micros: u64) {
    let active = count_active(shared, now_micros, shared.config.gamma_window_micros);
    if active >= 2 {
        return;
    }
    let previous = load_f32(&shared.resonance_milli);
    let decay = (-finite_f32(dt_millis) / 140.0).exp();
    store_f32(&shared.resonance_milli, previous * decay);
    let sync = load_f32(&shared.synchrony_milli);
    store_f32(&shared.synchrony_milli, sync * decay);
}

fn leader_exchange(shared: &Shared, idx: usize) -> f32 {
    let mut charge = 0.0_f32;
    for spike in shared.bus.drain(idx) {
        let gain = if spike.kind == KIND_RESONANCE {
            0.25
        } else {
            0.22
        };
        charge = finite_f32(spike.magnitude).mul_add(gain, charge);
    }
    let pending_bits = shared.pending_input[idx].swap(0, Ordering::AcqRel);
    charge += finite_f32(f32::from_bits(pending_bits));
    if charge > 0.0 {
        store_f32(&shared.drive_charge[idx], charge.min(4.0));
        let epoch = shared.drive_epoch[idx].load(Ordering::Acquire);
        shared.drive_epoch[idx].store(epoch.wrapping_add(1), Ordering::Release);
    }
    charge.min(4.0)
}

fn publish_fire(shared: &Shared, circuit: Circuit, idx: usize, magnitude: f32, now_micros: u64) {
    let bits = magnitude.to_bits();
    let _ = shared.fire_pending[idx].try_update(Ordering::AcqRel, Ordering::Acquire, |old| {
        if magnitude > f32::from_bits(old) {
            Some(bits)
        } else {
            None
        }
    });
    let pending = shared.fire_pending[idx].swap(0, Ordering::AcqRel);
    if pending != 0 {
        let spike = Spike {
            kind: circuit.spike_kind(),
            magnitude: finite_f32(f32::from_bits(pending)).clamp(0.15, 2.0),
        };
        let _ = shared.bus.broadcast(idx, spike);
        update_resonance(shared, now_micros, shared.config.gamma_window_micros);
    }
}

fn lane_profile(circuit: Circuit, lane: usize, lanes: usize) -> (f32, f32) {
    if lanes <= 1 {
        return (circuit.tau_millis(), 1.0);
    }
    let lane_index = u32::try_from(lane).unwrap_or(0);
    let lane_total = u32::try_from(lanes).unwrap_or(1);
    let ratio = u32_to_f32(lane_index) / u32_to_f32(lane_total.saturating_sub(1).max(1));
    let tau = circuit.tau_millis() * ratio.mul_add(0.36, 0.82);
    let gain = ratio.mul_add(0.20, 0.90);
    (tau, gain)
}

fn run_lane(shared: &Shared, circuit: Circuit, lane: usize, lanes: usize, global_index: usize) {
    let (tau, gain) = lane_profile(circuit, lane, lanes);
    let mut neuron = LiquidNeuron::with_params(tau, 0.08, 0.55);
    let mut synaptic = 0.0_f32;
    let mut seen_epoch = shared.drive_epoch[circuit.index()].load(Ordering::Acquire);
    let mut clock = LiquidClock::new();
    let idx = circuit.index();
    while !shared.stop.load(Ordering::Acquire) {
        let now = Instant::now();
        let dt = clock.advance(now);
        let mut activated = false;
        if lane == 0 {
            let charge = leader_exchange(shared, idx);
            if charge > 0.0 {
                synaptic = (synaptic + charge).min(4.0);
                activated = true;
            }
            seen_epoch = shared.drive_epoch[idx].load(Ordering::Acquire);
        } else {
            let epoch = shared.drive_epoch[idx].load(Ordering::Acquire);
            if epoch != seen_epoch {
                seen_epoch = epoch;
                let charge = load_f32(&shared.drive_charge[idx]);
                synaptic = (synaptic + charge).min(4.0);
                activated = true;
            }
        }
        synaptic *= (-dt / SYNAPTIC_TAU_MILLIS).exp();
        let drive = synaptic.mul_add(gain, circuit.base_drive());
        let fired = neuron.integrate(dt, drive);
        store_f32(&shared.lane_potentials[global_index], neuron.potential);
        store_f32(&shared.lane_velocities[global_index], neuron.velocity);
        if lane == 0 {
            store_f32(&shared.dt_millis_bits, dt);
        }
        let now_micros = micros_since(now, shared.origin);
        if let Some(amplitude) = fired {
            synaptic *= 0.25;
            shared.last_spike_micros[idx].store(now_micros.max(1), Ordering::Release);
            shared.spikes_total.fetch_add(1, Ordering::Relaxed);
            shared.spikes_per_circuit[idx].fetch_add(1, Ordering::Relaxed);
            activated = true;
            if lane == 0 {
                publish_fire(
                    shared,
                    circuit,
                    idx,
                    finite_f32(amplitude).clamp(0.15, 2.0),
                    now_micros,
                );
            } else {
                let bits = finite_f32(amplitude).clamp(0.15, 2.0).to_bits();
                let _ = shared.fire_pending[idx].try_update(
                    Ordering::AcqRel,
                    Ordering::Acquire,
                    |old| {
                        if f32::from_bits(bits) > f32::from_bits(old) {
                            Some(bits)
                        } else {
                            None
                        }
                    },
                );
            }
        }
        if lane == 0 {
            publish_fire(shared, circuit, idx, 0.0, now_micros);
            decay_resonance(shared, dt, now_micros);
        }
        let wait_ms = if activated {
            shared.config.active_sleep_millis
        } else {
            shared.config.idle_sleep_millis
        };
        wait_or_sleep(shared, Duration::from_millis(wait_ms.max(1)));
    }
}

pub fn spawn_workers(shared: &Arc<Shared>) -> Result<Vec<JoinHandle<()>>, String> {
    let total = shared.worker_count;
    let mut handles = Vec::with_capacity(total);
    for circuit in Circuit::ALL {
        let (offset, lanes) = circuit_lanes(circuit.index(), total);
        for lane in 0..lanes {
            let worker = Arc::clone(shared);
            let name = format!("bpc-spike-{}-{lane}", circuit.label());
            let handle = thread::Builder::new()
                .name(name)
                .spawn(move || run_lane(&worker, circuit, lane, lanes, offset + lane))
                .map_err(|error| error.to_string())?;
            handles.push(handle);
        }
    }
    Ok(handles)
}
