pub fn mod_safe_positive(value: i64, divisor: i64) -> i64 {
    let base: i64 = divisor & 255;
    if divisor == 0 {
        return 0;
    }
    if base == 0 {
        return 0;
    }
    value % base
}
