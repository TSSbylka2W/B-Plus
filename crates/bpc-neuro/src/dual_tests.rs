use super::{Dual, lif_threshold_margin, perturbed_margin, reward_slope, threshold_margin};

#[test]
fn dual_multiplication_obeys_nilpotent_epsilon() {
    let left = Dual::new(5, 2);
    let right = Dual::new(3, 7);
    assert_eq!(left.times(right), Dual::new(15, 5 * 7 + 2 * 3));
    let epsilon = Dual::new(0, 1);
    assert_eq!(epsilon.times(epsilon), Dual::new(0, 0));
    assert_eq!(left.plus(right), Dual::new(8, 9));
    assert_eq!(left.minus(right), Dual::new(2, -5));
    assert_eq!(left.scale(3), Dual::new(15, 6));
}

#[test]
fn threshold_margin_has_exact_threshold_derivative() {
    let potential = Dual::variable(50);
    let threshold = Dual::variable(48);
    let margin = lif_threshold_margin(potential, threshold);
    assert_eq!(margin, Dual::new(2, 0));
    let sensitivity = threshold_margin(50, 48);
    assert_eq!(sensitivity, Dual::new(2, -1));
    assert!(sensitivity.spike_reached());
    assert!(!threshold_margin(40, 48).spike_reached());
}

#[test]
fn forward_mode_reward_derivative_tracks_updates() {
    let potential = Dual::new(100, 0);
    let drive = Dual::new(37, 4);
    let total = potential.plus(drive);
    let margin = total.minus(Dual::constant(48));
    assert_eq!(margin, Dual::new(89, 4));
    assert_eq!(perturbed_margin(137, 48, 4), margin);
    let reward = reward_slope(12, 12);
    assert_eq!(reward.value, 12);
    assert_eq!(reward.slope, 12);
}
