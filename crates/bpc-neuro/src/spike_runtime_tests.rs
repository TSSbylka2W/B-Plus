use super::{
    CIRCUIT_COUNT, Circuit, MAX_LOGICAL_THREADS, SpikeRuntime, SpikeRuntimeConfig,
    planned_worker_count,
};
use std::thread;
use std::time::{Duration, Instant};

fn start_fast() -> Result<SpikeRuntime, String> {
    let config = SpikeRuntimeConfig {
        idle_sleep_millis: 8,
        active_sleep_millis: 1,
        gamma_window_micros: 60_000,
    };
    SpikeRuntime::start(config)
}

#[test]
fn circuits_run_in_parallel_and_integrate_real_dt() -> Result<(), String> {
    let runtime = start_fast()?;
    let first = runtime.snapshot();
    assert!(first.living);
    assert!(first.thread_count >= CIRCUIT_COUNT);
    assert_eq!(
        first.thread_count,
        planned_worker_count(first.logical_cpu_width)
    );
    assert!(first.thread_count <= MAX_LOGICAL_THREADS);
    assert!(first.logical_cpu_width >= 1);
    assert!(first.logical_cpu_width <= MAX_LOGICAL_THREADS);
    thread::sleep(Duration::from_millis(30));
    let second = runtime.snapshot();
    assert!(second.liquid.dt_millis > 0.0);
    for index in 0..CIRCUIT_COUNT {
        assert!(second.potentials[index].is_finite());
        assert!(second.velocities[index].is_finite());
    }
    Ok(())
}

#[test]
fn synchronous_stimulation_triggers_spikes_and_resonance() -> Result<(), String> {
    let runtime = start_fast()?;
    for circuit in Circuit::ALL {
        runtime.stimulate(circuit, 3.0);
    }
    let started = Instant::now();
    let mut best_resonance = 0_i32;
    let mut total_spikes = 0_u64;
    while started.elapsed() < Duration::from_millis(1200) {
        let snapshot = runtime.snapshot();
        best_resonance = best_resonance.max(snapshot.resonance_milli);
        total_spikes = total_spikes.max(snapshot.spikes_total);
        if total_spikes > 0 && best_resonance > 0 {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let final_snapshot = runtime.snapshot();
    assert!(
        total_spikes > 0,
        "no spikes recorded potentials={:?} dt={}",
        final_snapshot.potentials,
        final_snapshot.liquid.dt_millis
    );
    assert!(best_resonance > 0, "no resonance formed");
    Ok(())
}

#[test]
fn stop_joins_workers_and_marks_runtime_not_living() -> Result<(), String> {
    let mut runtime = start_fast()?;
    runtime.stimulate_input(0.5);
    thread::sleep(Duration::from_millis(20));
    runtime.stop();
    let snapshot = runtime.snapshot();
    assert!(!snapshot.living);
    assert_eq!(snapshot.thread_count, 0);
    Ok(())
}
