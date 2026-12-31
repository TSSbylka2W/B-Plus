pub fn swap_halves_mix(value: i64, salt: i64) -> i64 {
    let lower: i64 = value & 65535;
    let upper: i64 = (value >> 16) & 65535;
    let joined: i64 = (lower << 16) | upper;
    joined ^ salt
}
