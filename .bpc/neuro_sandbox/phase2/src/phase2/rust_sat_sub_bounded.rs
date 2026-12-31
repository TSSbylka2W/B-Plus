pub fn sat_sub_bounded(value: i64, delta: i64) -> i64 {
    let diff: i64 = value - delta;
    if diff < -512 {
        return -512;
    }
    if diff > 512 {
        return 512;
    }
    diff
}
