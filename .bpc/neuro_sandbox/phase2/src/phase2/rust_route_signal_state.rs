pub fn route_signal_state(mode: i64, request: i64) -> i64 {
    if mode == 0 {
        return request & 1;
    }
    if mode == 1 {
        return 2;
    }
    0
}
