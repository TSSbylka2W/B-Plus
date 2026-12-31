pub fn merge_nibble_flags(flags: i64, source: i64) -> i64 {
    let low: i64 = flags & 15;
    let masked: i64 = source & 15;
    let high: i64 = masked << 4;
    low | high
}
