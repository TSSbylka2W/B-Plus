pub fn sat_add_bounded(value: i64, delta: i64) -> i64 {
    let sum: i64 = value + delta;
    if sum > 1000 {
        return 1000;
    }
    if sum < -1000 {
        return -1000;
    }
    sum
}
