use super::{ActiveMask, AsyncWave, SnnCore};
use crate::spike7d::token_state;

#[test]
fn lif_layer_spikes_and_inhibits() {
    let mut model = SnnCore::with_sizes(&[64, 64, 32]);
    assert_eq!(model.synapse_count(), 64 * 64 + 64 * 32);
    let input = token_state(7, "fn");
    let output = model.forward(&input);
    assert_eq!(output.logits.len(), 32);
    assert_eq!(output.trace.layers.len(), 2);
    let first = &output.trace.layers[0];
    assert_ne!(first.pre.len(), 0);
    let _ = model.forward(&input);
}

#[test]
fn leak_reduces_idle_potential() {
    let mut model = SnnCore::with_sizes(&[8, 8]);
    model.layers[0].potentials = vec![100_i16; 8].into();
    let (_, scores) = model.layers[0].step(&[]);
    assert!(scores.iter().all(|value| *value == 75));
}

#[test]
fn active_mask_walks_only_spiking_bits() {
    let mut mask = ActiveMask::new(256);
    mask.insert(3);
    mask.insert(131);
    assert_eq!(mask.to_indices(), vec![3, 131]);
    let mut wave = AsyncWave::new(2);
    wave.seed_from_state(&token_state(9, "let"), 1792);
    assert!(!wave.active(0).is_some_and(ActiveMask::is_empty));
}
