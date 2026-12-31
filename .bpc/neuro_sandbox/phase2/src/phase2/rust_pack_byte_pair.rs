pub fn pack_byte_pair(high_value: i64, low_value: i64) -> i64 {
    let high: i64 = high_value & 255;
    let low: i64 = low_value & 255;
    low | (high << 8)
}
