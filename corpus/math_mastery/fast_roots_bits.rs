pub fn integer_sqrt(value: u64) -> u64 {
    if value < 2 {
        return value;
    }
    let mut guess = 1_u64 << (64 - value.leading_zeros()).div_ceil(2);
    loop {
        let next = (guess + value / guess) >> 1;
        if next >= guess {
            return guess;
        }
        guess = next;
    }
}

pub fn integer_cbrt(value: u64) -> u64 {
    if value < 2 {
        return value;
    }
    let mut guess = 1_u64 << (64 - value.leading_zeros()).div_ceil(3);
    loop {
        let square = u128::from(guess) * u128::from(guess);
        let next = ((2_u128 * u128::from(guess) + u128::from(value) / square) / 3) as u64;
        if next >= guess {
            return verify_cbrt(guess, value);
        }
        guess = next;
    }
}

fn verify_cbrt(guess: u64, value: u64) -> u64 {
    let mut current = guess;
    while u128::from(current).pow(3) > u128::from(value) {
        current = current.saturating_sub(1);
    }
    current
}

pub fn reverse_bits32(mut value: u32) -> u32 {
    value = ((value >> 1) & 0x5555_5555) | ((value & 0x5555_5555) << 1);
    value = ((value >> 2) & 0x3333_3333) | ((value & 0x3333_3333) << 2);
    value = ((value >> 4) & 0x0f0f_0f0f) | ((value & 0x0f0f_0f0f) << 4);
    value.rotate_left(8).swap_bytes()
}

pub fn swap_adjacent_pairs(value: u64) -> u64 {
    ((value & 0x5555_5555_5555_5555) << 1) | ((value >> 1) & 0x5555_5555_5555_5555)
}

pub fn pade_tanh_coefficient(index: usize) -> i64 {
    match index {
        0 => 1,
        1 => -3,
        2 => 1,
        _ => 0,
    }
}
