use super::{
    BraidMatrix, braid_generator, braid_inverse_generator, braid_word, call_fingerprint,
    element_from_plane, factor_out_left, factor_out_right, fingerprint_plane, pack_ids,
};
use crate::galois256::gf_from_u64;

#[test]
fn braid_generators_satisfy_artin_relation_and_do_not_commute() {
    let first = braid_generator(0).expect("first generator");
    let second = braid_generator(1).expect("second generator");
    assert_eq!(
        first.compose(second).compose(first),
        second.compose(first).compose(second)
    );
    assert_ne!(first.compose(second), second.compose(first));
    let inverse = braid_inverse_generator(0).expect("inverse generator");
    assert_eq!(first.compose(inverse), BraidMatrix::identity());
    assert_eq!(inverse.compose(first), BraidMatrix::identity());
    let word = braid_word(&[1, 2, -1, -2]).expect("valid braid word");
    assert_eq!(word.determinant(), super::gf_one());
    assert!(braid_word(&[7]).is_none());
}

#[test]
fn packed_ids_are_injective_and_ordered() {
    assert_ne!(pack_ids(&[1, 2, 3]), pack_ids(&[1, 3, 2]));
    assert_ne!(pack_ids(&[1]), pack_ids(&[2]));
    assert_eq!(pack_ids(&[1]), pack_ids(&[1]));
    let packed = pack_ids(&[0x1111_2222, 0x3333_4444]);
    let words = packed.words();
    assert_eq!(words[0], 0x3333_4444_1111_2222);
}

#[test]
fn fingerprint_factors_recover_by_division() {
    let fingerprint = call_fingerprint(12, 340, &[7, 8, 9]);
    assert_eq!(
        fingerprint.extract_call(),
        Some(element_from_plane(pack_ids(&[12])))
    );
    assert_eq!(
        fingerprint.extract_type(),
        Some(element_from_plane(pack_ids(&[340])))
    );
    assert_eq!(
        fingerprint.extract_args(),
        Some(element_from_plane(pack_ids(&[7, 8, 9])))
    );
    let other = call_fingerprint(12, 340, &[9, 8, 7]);
    assert_ne!(fingerprint.value, other.value);
    let swapped = call_fingerprint(340, 12, &[7, 8, 9]);
    assert_ne!(fingerprint.value, swapped.value);
}

#[test]
fn plane_fingerprint_is_order_sensitive_and_invertible() {
    let part = |value: u64| element_from_plane(gf_from_u64(value));
    let total = fingerprint_plane(&[gf_from_u64(3), gf_from_u64(5), gf_from_u64(9)]);
    let reversed = fingerprint_plane(&[gf_from_u64(9), gf_from_u64(5), gf_from_u64(3)]);
    assert_ne!(total, reversed);
    let tail = factor_out_left(part(3), total).expect("left division");
    assert_eq!(tail, fingerprint_plane(&[gf_from_u64(5), gf_from_u64(9)]));
    let middle = factor_out_right(tail, part(9)).expect("right division");
    assert_eq!(middle, part(5));
}
