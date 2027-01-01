use super::{SnnTrainer, surrogate_fast_sigmoid};
use crate::snn_trainer_gpu::GpuStdp;

#[test]
fn sparse_init_is_calibrated_and_sparse() {
    let trainer = SnnTrainer::new(16).expect("trainer");
    let nonzero = trainer.nonzero_weights();
    assert!(nonzero > 0);
    assert!(nonzero < trainer.weights().len());
    assert!(nonzero * 100 < trainer.weights().len() * 30);
    assert!(trainer.weights().iter().all(|value| value.abs() <= 64));
}

#[test]
fn surrogate_fast_sigmoid_decays_with_margin() {
    let zero = surrogate_fast_sigmoid(0, 4000);
    let moderate = surrogate_fast_sigmoid(1000, 4000);
    let far = surrogate_fast_sigmoid(5000, 4000);
    assert_eq!(zero, 1000);
    assert!(moderate > 0 && moderate < zero);
    assert!(far < moderate);
}

#[test]
fn supervised_training_updates_weights_and_eligibility() {
    let mut trainer = SnnTrainer::new(8).expect("trainer");
    trainer.supervised_lr_milli = 512;
    trainer.weights[0] = 1;
    let mut drive = vec![0_i32; 64];
    for tick in 0..8 {
        for post in 0..8 {
            if tick == (post % 4) * 2 {
                drive[tick * 8 + post] = 60;
            }
        }
    }
    let target = vec![0_u32; 8];
    let report = trainer.train_supervised(&drive, 8, &target).expect("train");
    assert!(report.total_spikes > 0);
    assert!(report.updates > 0);
    assert!(report.eligibility_peak > 0);
    assert!(report.active_ratio_ppm > 0);
}

#[test]
fn compiler_reward_modulates_weights_by_eligibility() {
    let mut trainer = SnnTrainer::new(8).expect("trainer");
    trainer.eligibility = vec![1000_i32; 64];
    let weights_before = trainer.weights().to_vec();
    let positive = trainer.apply_compiler_reward(1000);
    assert!(positive.updates > 0);
    assert!(positive.positive > positive.negative);
    assert_eq!(trainer.eligibility()[0], 900);
    let after_positive = trainer.weights().to_vec();
    assert_ne!(weights_before, after_positive);
    let negative = trainer.apply_compiler_reward(-1000);
    assert!(negative.negative > 0);
    assert_eq!(trainer.eligibility()[0], 810);
}

#[test]
fn gpu_stdp_matches_cpu_reference() {
    let mut trainer = SnnTrainer::new(8).expect("trainer");
    trainer.eligibility = (0..64).map(|index| (index % 11 - 5) * 100).collect();
    trainer.weights = (0..64)
        .map(|index| i8::try_from(index % 13 - 6).unwrap_or(0))
        .collect();
    let Ok(gpu) = GpuStdp::new() else {
        return;
    };
    let mut gpu_weights = trainer.weights.clone();
    let mut gpu_eligibility = trainer.eligibility.clone();
    let config = trainer.reward_config(700);
    let gpu_updates = gpu
        .apply(&mut gpu_weights, &mut gpu_eligibility, &config)
        .expect("gpu stdp");
    let cpu_report = trainer.apply_compiler_reward(700);
    assert_eq!(gpu_updates, cpu_report.updates);
    assert_eq!(gpu_weights, trainer.weights);
    assert_eq!(gpu_eligibility, trainer.eligibility);
}
