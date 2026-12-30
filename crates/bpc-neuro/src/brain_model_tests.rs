use super::{BrainModel, BrainShape};

#[test]
fn layered_brain_roundtrips_and_keeps_param_budget() {
    let shape = BrainShape::new(32, 3).expect("shape");
    let mut model = BrainModel::new(shape).expect("model");
    assert_eq!(model.weights.len(), 3 * 32 * 32);
    let updates = model.apply_context_reward(&[1, 2, 3], &[4, 5], 1000);
    assert!(updates > 0);
    let big = BrainShape::big_default().expect("big");
    assert_eq!(big.layers, 64);
    assert_eq!(big.neurons, 4096);
    assert_eq!(big.params(), 1_073_741_824);
    assert_eq!(big.params() / (1024 * 1024), 1024);
}

#[test]
fn dense_token_rewards_update_last_layer() {
    let shape = BrainShape::new(16, 2).expect("shape");
    let mut model = BrainModel::new(shape).expect("model");
    let before = model.weights.clone();
    let updates = model.apply_token_rewards(&[1, 2, 3], &[4, 5, 6], &[120, -400, 0]);
    assert!(updates > 0);
    assert_ne!(before, model.weights);
    let _ = model.transition_score(&[1, 2, 3], 4);
}
