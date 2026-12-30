use super::{GpuSnn, run_cpu_reference};
use crate::gpu_snn_types::{
    AXES, BRAID_BITS, GpuSnnConfig, REFRACTORY_TICKS, STATE_STRIDE,
};

fn patterned_weights(neurons: usize) -> Vec<i8> {
    let count = neurons.saturating_mul(neurons);
    (0..count)
        .map(|index| {
            let value = i64::try_from((index * 17) % 13).unwrap_or(0) - 6;
            i8::try_from(value).unwrap_or(0)
        })
        .collect()
}

fn patterned_drive(neurons: usize, batch: usize) -> Vec<i32> {
    let count = batch.saturating_mul(neurons);
    (0..count)
        .map(|index| i32::try_from((index * 31) % 140 + 40).unwrap_or(0))
        .collect()
}

#[test]
fn constants_follow_seven_axis_contract() {
    assert_eq!(AXES, 7);
    assert_eq!(BRAID_BITS, 7 * 256);
    assert_eq!(REFRACTORY_TICKS, 12);
    const { assert!(STATE_STRIDE >= 59) };
}

#[test]
fn homeostasis_keeps_interest_band_and_thresholds_stable() {
    let config = GpuSnnConfig::new(64, 1, 1).expect("config");
    let weights = vec![0_i8; 64 * 64];
    let mut drive = vec![0_i32; 64];
    drive[3] = 90;
    drive[17] = 90;
    let output = run_cpu_reference(&config, &weights, &drive).expect("cpu run");
    assert_eq!(output.tick_spikes.first().copied(), Some(2));
    assert!(output.thresholds.iter().copied().all(|value| value == 48));
}

#[test]
fn homeostasis_raises_thresholds_on_burst() {
    let config = GpuSnnConfig::new(32, 2, 2).expect("config");
    let weights = vec![0_i8; 32 * 32];
    let drive = vec![120_i32; 64];
    let output = run_cpu_reference(&config, &weights, &drive).expect("cpu run");
    assert_eq!(output.tick_spikes.first().copied(), Some(64));
    assert_eq!(output.tick_spikes.get(1).copied(), Some(0));
    assert!(output.thresholds.iter().all(|value| *value > 48));
}

#[test]
fn gpu_matches_cpu_reference() {
    let config = GpuSnnConfig::new(16, 4, 4).expect("config");
    let weights = patterned_weights(16);
    let drive = patterned_drive(16, 4);
    let cpu = run_cpu_reference(&config, &weights, &drive).expect("cpu");
    let Ok(gpu) = GpuSnn::new() else {
        return;
    };
    let result = gpu.run(&config, &weights, &drive).expect("gpu");
    assert_eq!(result.backend.label(), "gpu-wgpu");
    assert_eq!(result.tick_spikes, cpu.tick_spikes);
    assert_eq!(result.thresholds, cpu.thresholds);
    assert_eq!(result.state, cpu.state);
}

#[test]
fn gpu_runs_large_batch_with_homeostasis() {
    let config = GpuSnnConfig::new(16, 128, 3).expect("config");
    let weights = patterned_weights(16);
    let drive = patterned_drive(16, 128);
    let cpu = run_cpu_reference(&config, &weights, &drive).expect("cpu");
    let Ok(gpu) = GpuSnn::new() else {
        return;
    };
    let result = gpu.run(&config, &weights, &drive).expect("gpu");
    assert_eq!(result.spikes.len(), 128 * 16);
    assert_eq!(result.tick_spikes, cpu.tick_spikes);
    assert_eq!(result.state, cpu.state);
}
