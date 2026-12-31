pub fn sat_shift_bounded(value: i64, amount: i64) -> i64 {
    let shift_by: i64 = amount & 7;
    let shifted: i64 = value << shift_by;
    if shifted > 2048 {
        return 2048;
    }
    if shifted < -2048 {
        return -2048;
    }
    shifted
}
