use super::{LiquidClock, LiquidMind, LiquidNeuron};
use std::time::{Duration, Instant};

#[test]
fn lif_decays_toward_rest_and_fires_above_threshold() {
    let mut neuron = LiquidNeuron::with_params(100.0, 0.1, 1.0);
    neuron.potential = 0.9;
    let mut fired = None;
    for _ in 0..40 {
        fired = neuron.integrate(10.0, 0.0);
    }
    assert!(fired.is_none());
    assert!(neuron.potential < 0.2, "{}", neuron.potential);
    let mut heavy = LiquidNeuron::with_params(80.0, 0.1, 1.0);
    let mut spike = None;
    for _ in 0..20 {
        spike = spike.or_else(|| heavy.integrate(10.0, 3.0));
    }
    assert!(spike.is_some());
    assert!(heavy.spikes >= 1);
    assert!(heavy.potential <= heavy.threshold);
}

#[test]
fn clock_uses_real_monotonic_nanoseconds() {
    let origin = Instant::now();
    let mut clock = LiquidClock::at(origin);
    let dt = clock.advance(origin + Duration::from_millis(25));
    assert!((dt - 25.0).abs() < 0.2, "{dt}");
    let zero = clock.advance(origin);
    assert_eq!(zero, 0.0);
}

#[test]
fn liquid_mind_evolves_silently_and_shifts_phase_with_impulses() {
    let origin = Instant::now();
    let mut quiet = LiquidMind::at(origin);
    let first = quiet.advance(origin + Duration::from_millis(40), 0.0);
    let second = quiet.advance(origin + Duration::from_millis(120), 0.0);
    assert!(first.dt_millis > 30.0);
    assert!(second.dt_millis > 60.0);
    let mut driven = LiquidMind::at(origin);
    for step in 1..=8_u64 {
        driven.advance(origin + Duration::from_millis(step * 20), 2.0);
    }
    let snapshot = driven.advance(origin + Duration::from_millis(180), 2.0);
    assert!(snapshot.phase_milli > 0 || snapshot.phase_velocity_milli > 0);
    assert!(snapshot.emotion_milli > 0);
    assert!(snapshot.arousal_milli > 0);
    assert!(snapshot.impulses >= 8);
}
