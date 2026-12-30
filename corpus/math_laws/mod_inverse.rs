pub fn modular_inverse_z64(odd: u64) -> u64 {
    let mut inverse = 1_u64;
    let mut step = 0;
    while step < 6 {
        inverse = inverse.wrapping_mul(2_u64.wrapping_sub(odd.wrapping_mul(inverse)));
        step += 1;
    }
    inverse
}

pub fn fast_div_odd(value: u64, divisor: u64) -> u64 {
    let inverse = modular_inverse_z64(divisor);
    ((u128::from(value) * u128::from(inverse)) >> 64) as u64
}

pub fn fast_div_pow2(value: u64, shift: u32) -> u64 {
    value >> shift
}

pub fn fast_mod_pow2(value: u64, shift: u32) -> u64 {
    value & ((1_u64 << shift).wrapping_sub(1))
}
