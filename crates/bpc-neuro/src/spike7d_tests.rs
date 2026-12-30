use super::{SpikeState7D, role_state, token_state};

#[test]
fn xor_bind_is_involutive_and_aligned() {
    assert!(std::mem::align_of::<SpikeState7D>() >= 64);
    let left = token_state(10, "fn");
    let right = token_state(20, "BitPlane<256>");
    let bound = left.xor_bind(&right);
    assert_eq!(bound.xor_bind(&right), left);
    assert_ne!(bound, left);
}

#[test]
fn galois_bind_is_invertible_and_order_sensitive() {
    let left = token_state(10, "fn");
    let right = role_state(9);
    let bound = left.galois_bind(&right);
    assert_eq!(bound.galois_bind(&right.galois_inverse()), left);
    assert_eq!(left.bind_role(9), bound);
    assert_ne!(left.bind_role(9), left.bind_role(10));
}

#[test]
fn bundle_vote_keeps_majority_bits() {
    let first = token_state(1, "fn");
    let second = token_state(2, "struct");
    let third = token_state(3, "fn");
    let voted = SpikeState7D::bundle_vote(&[first, second, third]);
    let first_second = first.xor_bind(&second);
    assert_ne!(voted, first_second);
    let same = SpikeState7D::bundle_vote(&[first, first, first]);
    assert_eq!(same, first);
}

#[test]
fn resonance_counts_shared_bits() {
    let state = token_state(42, "u8x32");
    assert_eq!(
        state.popcount_resonance(&state),
        crate::usize_to_u32(state.active_bits().len())
    );
    assert_eq!(state.popcount_resonance(&SpikeState7D::empty()), 0);
    assert!(state.popcount_resonance(&role_state(7)) > 0);
}
