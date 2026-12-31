pub fn sat_avg_bounded(first: i64, second: i64) -> i64 {
    let total: i64 = first + second;
    let half: i64 = total / 2;
    if half > 250 {
        return 250;
    }
    if half < -250 {
        return -250;
    }
    half
}
