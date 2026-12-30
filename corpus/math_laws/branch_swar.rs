pub fn truth_to_anf(truth: &[u8; 256]) -> [u8; 256] {
    let mut anf = *truth;
    for bit in 0..8_usize {
        let mask_bit = 1_usize << bit;
        for mask in 0..256_usize {
            if mask & mask_bit != 0 {
                anf[mask] ^= anf[mask ^ mask_bit];
            }
        }
    }
    anf
}

pub fn anf_evaluate(anf: &[u8; 256], arguments: u8) -> u8 {
    let mut result = 0_u8;
    for subset in 0..=255_u8 {
        if subset & !arguments == 0 {
            result ^= anf[usize::from(subset)];
        }
    }
    result & 1
}

pub fn branchless_parity(value: i64) -> bool {
    (value & 1) == 0
}

pub fn swar_zero_byte(word: u64) -> u64 {
    let x = word;
    (x.wrapping_sub(0x0101_0101_0101_0101)) & !x & 0x8080_8080_8080_8080
}

pub fn lut_select(index: usize, table: &[i64; 8]) -> i64 {
    table[index & 7]
}

pub fn branchless_clamp(value: i64, low: i64, high: i64) -> i64 {
    let below = i64::from(value < low);
    let above = i64::from(value > high);
    (value & !(-below)) | (low & -below) | (high & -above)
}
