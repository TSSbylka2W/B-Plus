pub fn next_door_state(mode: i64, pulse: i64) -> i64 {
    if mode == 0 {
        return pulse & 1;
    }
    if mode == 1 {
        return 2;
    }
    if mode == 2 {
        return 3;
    }
    pulse & 1
}
