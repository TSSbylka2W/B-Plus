pub fn splice_bit_window(base: i64, patch: i64) -> i64 {
    let window: i64 = patch & 31;
    let cleared: i64 = base & -32;
    cleared | window
}
