use crate::liquid_time::{LiquidClock, LiquidNeuron, finite_f32, u32_to_f32};
use crate::spike_runtime::{CIRCUIT_COUNT, Circuit, SYNAPTIC_TAU_MILLIS, SpikeRuntimeConfig};
use crate::spike_bus::{
    KIND_RESONANCE, Spike, SpikeBus,
};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(crate) struct Shared {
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
    pub config: SpikeRuntimeConfig,
}

pub(crate) fn new_shared(config: SpikeRuntimeConfig) -> Arc<Shared> {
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
        config,
    })
}

fn lock_epoch(shared: &Shared) -> MutexGuard<'_, u64> {
    match shared.epoch.lock() {
        Ok(guard) => guard,
        Err(poison) => poison.into_inner(),
    }
}

pub(crate) fn wake_all(shared: &Shared) {
    let mut epoch = lock_epoch(shared);
    *epoch = epoch.wrapping_add(1);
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

pub(crate) fn store_f32(slot: &AtomicU32, value: f32) {
    slot.store(finite_f32(value).to_bits(), Ordering::Relaxed);
}

pub(crate) fn load_f32(slot: &AtomicU32) -> f32 {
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

fn run_circuit(shared: Arc<Shared>, circuit: Circuit) {
    let mut neuron = LiquidNeuron::with_params(circuit.tau_millis(), 0.08, 0.55);
    let mut synaptic = 0.0_f32;
    let mut clock = LiquidClock::new();
    let idx = circuit.index();
    while !shared.stop.load(Ordering::Acquire) {
        let now = Instant::now();
        let dt = clock.advance(now);
        let mut activated = false;
        for spike in shared.bus.drain(idx) {
            let gain = if spike.kind == KIND_RESONANCE { 0.25 } else { 0.22 };
            synaptic = (synaptic + finite_f32(spike.magnitude) * gain).min(4.0);
            activated = true;
        }
        let pending_bits = shared.pending_input[idx].swap(0, Ordering::AcqRel);
        let pending = finite_f32(f32::from_bits(pending_bits));
        if pending > 0.0 {
            synaptic = (synaptic + pending).min(4.0);
            activated = true;
        }
        synaptic *= (-dt / SYNAPTIC_TAU_MILLIS).exp();
        let drive = circuit.base_drive() + synaptic;
        let fired = neuron.integrate(dt, drive);
        store_f32(&shared.potentials[idx], neuron.potential);
        store_f32(&shared.velocities[idx], neuron.velocity);
        store_f32(&shared.dt_millis_bits, dt);
        let now_micros = micros_since(now, shared.origin);
        if let Some(amplitude) = fired {
            synaptic *= 0.25;
            shared.last_spike_micros[idx].store(now_micros.max(1), Ordering::Release);
            shared.spikes_total.fetch_add(1, Ordering::Relaxed);
            shared.spikes_per_circuit[idx].fetch_add(1, Ordering::Relaxed);
            let magnitude = finite_f32(amplitude).clamp(0.15, 2.0);
            let spike = Spike { kind: circuit.spike_kind(), magnitude };
            let _ = shared.bus.broadcast(idx, spike);
            update_resonance(&shared, now_micros, shared.config.gamma_window_micros);
            activated = true;
        }
        decay_resonance(&shared, dt, now_micros);
        let wait_ms = if activated {
            shared.config.active_sleep_millis
        } else {
            shared.config.idle_sleep_millis
        };
        wait_or_sleep(&shared, Duration::from_millis(wait_ms.max(1)));
    }
}

pub(crate) fn spawn_workers(shared: &Arc<Shared>) -> Result<Vec<JoinHandle<()>>, String> {
    let mut handles = Vec::with_capacity(CIRCUIT_COUNT);
    for circuit in Circuit::ALL {
        let worker = Arc::clone(shared);
        let name = format!("bpc-spike-{}", circuit.label());
        let handle = thread::Builder::new()
            .name(name)
            .spawn(move || run_circuit(worker, circuit))
            .map_err(|error| error.to_string())?;
        handles.push(handle);
    }
    Ok(handles)
}
