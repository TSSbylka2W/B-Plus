use bpc_neuro::calibration::{CalibrationDoc, CalibrationSet, CalibrationSource};
use bpc_neuro::domain_prune::terminal_calibration_docs;
use bpc_neuro::model_prune::{calibration_features, prune_f32_in_place};

fn calibration() -> CalibrationSet {
    let mut docs = vec![CalibrationDoc {
        source: CalibrationSource::RustCompiler,
        path: "crates/demo.rs".to_owned(),
        text: "cargo build bpc check error[E0308] fn main".to_owned(),
    }];
    docs.extend(terminal_calibration_docs());
    CalibrationSet { docs }
}

#[test]
fn streaming_prune_keeps_quarter_and_strongest_weight() {
    let calibration = calibration();
    let features = calibration_features(&calibration, 8, 8);
    assert!(features.is_ok());
    let Ok(features) = features else {
        return;
    };
    let mut weights = vec![1.0_f32; 64];
    weights[3] = 100.0;
    let result = prune_f32_in_place(&mut weights, 8, 8, &features, 25, 8);
    assert!(result.is_ok());
    let Ok(stats) = result else {
        return;
    };
    assert_eq!(stats.total_synapses, 64);
    assert_eq!(stats.kept_synapses, 16);
    assert_eq!(stats.kept_percent(), 25);
    assert_eq!(stats.terminal_docs, 8);
    assert_eq!(weights.iter().filter(|value| **value != 0.0).count(), 16);
    assert_eq!(weights[3].to_bits(), 100.0_f32.to_bits());
    assert!(stats.threshold > 0.0);
}

#[test]
fn streaming_prune_handles_all_zero_and_invalid_percent() {
    let calibration = calibration();
    let features = calibration_features(&calibration, 4, 8);
    let Ok(features) = features else {
        return;
    };
    let mut zeros = vec![0.0_f32; 16];
    let result = prune_f32_in_place(&mut zeros, 4, 4, &features, 25, 8);
    assert!(result.is_ok());
    assert!(result.is_ok_and(|stats| stats.kept_synapses == 0));
    let mut weights = vec![1.0_f32; 16];
    assert!(prune_f32_in_place(&mut weights, 4, 4, &features, 0, 8).is_err());
    assert!(prune_f32_in_place(&mut weights, 3, 4, &features, 25, 8).is_err());
}

#[test]
fn streaming_prune_handles_100_percent_and_tiny_matrix() {
    let calibration = calibration();
    let features = calibration_features(&calibration, 2, 8);
    let Ok(features) = features else {
        return;
    };
    let mut weights = vec![1.0_f32, 0.0, 2.0, 0.0];
    let result = prune_f32_in_place(&mut weights, 1, 4, &features, 100, 8);
    assert!(result.is_ok());
    let Ok(stats) = result else {
        return;
    };
    assert_eq!(stats.kept_synapses, 2);
    assert_eq!(weights[0], 1.0);
    assert_eq!(weights[2], 2.0);
}
