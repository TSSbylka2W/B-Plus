pub fn sat_mul_bounded(value: i64, factor: i64) -> i64 {
    let scaled: i64 = value * factor;
    if scaled > 4096 {
        return 4096;
    }
    if scaled < -4096 {
        return -4096;
    }
    scaled
}
