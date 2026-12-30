pub fn inverse_odd_mod_2_64(value: u64) -> u64 {
    let mut inverse = 1_u64;
    for _ in 0..6 {
        inverse = inverse.wrapping_mul(2_u64.wrapping_sub(value.wrapping_mul(inverse)));
    }
    inverse
}

pub fn mul_high_u64(left: u64, right: u64) -> u64 {
    let product = u128::from(left) * u128::from(right);
    (product >> 64) as u64
}

pub fn fast_div_odd(left: u64, inverse: u64) -> u64 {
    mul_high_u64(left, inverse)
}

pub fn fast_mod_pow2(value: u64, shift: u32) -> u64 {
    if shift >= 64 {
        return value;
    }
    value & ((1_u64 << shift) - 1)
}

pub fn magic_multiplier(divisor: u64, shift: u32) -> u64 {
    if divisor == 0 {
        return 0;
    }
    let numerator = (1_u128 << (64 + shift)) / u128::from(divisor);
    (numerator + 1) as u64
}

pub fn verify_inverse(value: u64, inverse: u64) -> bool {
    value.wrapping_mul(inverse) == 1
}
