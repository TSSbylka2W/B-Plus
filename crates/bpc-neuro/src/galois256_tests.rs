use super::{
    REDUCTION_POLY, gf_add, gf_div, gf_from_u64, gf_inv, gf_mul, gf_one, gf_pow, gf_square, gf_x,
    gf_zero, xtime,
};
use crate::spike7d::BitPlane256;

const FIELD_MODULUS: [u64; 5] = [REDUCTION_POLY, 0, 0, 0, 1];

fn big_degree(value: &[u64; 5]) -> Option<usize> {
    for index in (0..5).rev() {
        if value[index] != 0 {
            let zeros = usize::try_from(value[index].leading_zeros()).unwrap_or(64);
            return Some(index * 64 + 63 - zeros);
        }
    }
    None
}

fn big_xor(left: &[u64; 5], right: &[u64; 5]) -> [u64; 5] {
    let mut out = [0_u64; 5];
    for (slot, (first, second)) in out.iter_mut().zip(left.iter().zip(right.iter())) {
        *slot = first ^ second;
    }
    out
}

fn big_shl(value: &[u64; 5], shift: usize) -> [u64; 5] {
    let word_shift = shift / 64;
    let bit_shift = shift % 64;
    let mut out = [0_u64; 5];
    for (index, slot) in out.iter_mut().enumerate() {
        let Some(source) = index.checked_sub(word_shift) else {
            continue;
        };
        let shifted = value[source] << bit_shift;
        let carry = if bit_shift > 0 && source > 0 {
            value[source - 1] >> (64 - bit_shift)
        } else {
            0
        };
        *slot = shifted | carry;
    }
    out
}

fn big_mod(mut value: [u64; 5], divisor: &[u64; 5]) -> [u64; 5] {
    let Some(base) = big_degree(divisor) else {
        return value;
    };
    while let Some(top) = big_degree(&value) {
        if top < base {
            break;
        }
        value = big_xor(&value, &big_shl(divisor, top - base));
    }
    value
}

fn big_gcd(mut left: [u64; 5], mut right: [u64; 5]) -> [u64; 5] {
    while big_degree(&right).is_some() {
        let remainder = big_mod(left, &right);
        left = right;
        right = remainder;
    }
    left
}

fn lifted(value: BitPlane256) -> [u64; 5] {
    let words = value.words();
    [words[0], words[1], words[2], words[3], 0]
}

#[test]
fn field_axioms_hold_for_sample_values() {
    let a = gf_from_u64(0x0123_4567_89ab_cdef);
    let b = BitPlane256::from_words([0xdead_beef, 17, 0x1234, 0x8000_0000_0000_0001]);
    let c = BitPlane256::from_words([3, 5, 7, 11]);
    assert_eq!(gf_add(a, gf_zero()), a);
    assert_eq!(gf_add(a, a), gf_zero());
    assert_eq!(gf_mul(a, gf_one()), a);
    assert_eq!(gf_mul(a, b), gf_mul(b, a));
    assert_eq!(gf_mul(a, gf_add(b, c)), gf_add(gf_mul(a, b), gf_mul(a, c)));
    assert_eq!(gf_mul(gf_mul(a, b), c), gf_mul(a, gf_mul(b, c)));
    assert_eq!(gf_square(a), gf_mul(a, a));
    let inverse = gf_inv(a).expect("nonzero element is invertible");
    assert_eq!(gf_mul(a, inverse), gf_one());
    assert_eq!(gf_div(b, a), Some(gf_mul(b, inverse)));
    assert_eq!(gf_inv(gf_zero()), None);
    assert_eq!(gf_pow(a, 5), gf_mul(gf_mul(gf_square(a), gf_square(a)), a));
}

#[test]
fn modulus_reduces_x_to_the_256() {
    let mut value = gf_one();
    for _ in 0..256 {
        value = xtime(value);
    }
    assert_eq!(value, gf_from_u64(REDUCTION_POLY));
    assert_eq!(
        gf_mul(gf_pow(gf_x(), 255), gf_x()),
        gf_from_u64(REDUCTION_POLY)
    );
}

#[test]
fn modulus_is_irreducible_by_rabin() {
    let x = gf_x();
    let mut frobenius = x;
    for _ in 0..256 {
        frobenius = gf_square(frobenius);
    }
    assert_eq!(frobenius, x);
    let mut half = x;
    for _ in 0..128 {
        half = gf_square(half);
    }
    let difference = gf_add(half, x);
    let divisor = big_gcd(lifted(difference), FIELD_MODULUS);
    assert_eq!(divisor, [1, 0, 0, 0, 0]);
}
