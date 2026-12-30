pub const CACHE_LINE_BYTES: usize = 64;

pub fn opt_bit_packing(first: i64, second: i64, third: i64, fourth: i64) -> i64 {
    (first & 255) | ((second & 255) << 8) | ((third & 255) << 16) | ((fourth & 255) << 24)
}

pub fn opt_bit_unpack(word: i64, shift: i64) -> i64 {
    (word >> shift) & 255
}

pub fn opt_lut_synth(index: usize, table: &[i64; 8]) -> i64 {
    table[index & 7]
}

pub fn opt_branchless_select(condition: bool, first: i64, second: i64) -> i64 {
    let mask = -(i64::from(condition));
    (first & mask) | (second & !mask)
}

pub fn opt_swar_zero_byte(word: u64) -> u64 {
    word.wrapping_sub(0x0101_0101_0101_0101) & !word & 0x8080_8080_8080_8080
}

pub fn opt_polyhedral_tile_start(index: usize) -> usize {
    (index / CACHE_LINE_BYTES) * CACHE_LINE_BYTES
}

pub fn opt_memory_pack_lane(index: usize) -> usize {
    index & 7
}

pub fn opt_interval_div_pow2(value: i64, shift: i64) -> i64 {
    if value >= 0 && shift > 0 && shift < 63 {
        return value >> shift;
    }
    value
}

pub fn opt_knownbits_mask(value: i64, bits: i64) -> i64 {
    value & ((1_i64 << bits) - 1)
}

pub fn opt_granlund_magic_shift(value: u64) -> u64 {
    value >> 3
}

pub fn opt_cache_line_index(byte_offset: usize) -> usize {
    byte_offset >> 6
}
