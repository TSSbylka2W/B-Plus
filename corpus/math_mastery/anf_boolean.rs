pub fn mobius_transform(coefficients: &mut [u8; 256]) {
    for bit in 0..8_u8 {
        let flag = 1_u8 << bit;
        for mask in 0..256_usize {
            if mask & usize::from(flag) != 0 {
                coefficients[mask] ^= coefficients[mask ^ usize::from(flag)];
            }
        }
    }
}

pub fn eval_anf(coefficients: &[u8; 256], input: u8) -> u8 {
    let mut result = 0_u8;
    for (mask, &coefficient) in coefficients.iter().enumerate() {
        let small = u8::try_from(mask).unwrap_or(0);
        if small & !input == 0 && coefficient != 0 {
            result ^= 1;
        }
    }
    result
}

pub fn swar_parity8(value: u64) -> u8 {
    let folded = value ^ (value >> 32);
    let folded = folded ^ (folded >> 16);
    let folded = folded ^ (folded >> 8);
    let folded = folded ^ (folded >> 4);
    (folded & 1) as u8
}

pub fn branchless_select(condition: bool, when_true: i64, when_false: i64) -> i64 {
    let mask = -i64::from(condition);
    (when_true & mask) | (when_false & !mask)
}

pub fn lut_decision(table: &[i64; 8], index: usize) -> i64 {
    table[index & 7]
}

pub fn quine_term(input: u64, mask: u64, values: u64) -> bool {
    (input & mask) == (values & mask)
}
