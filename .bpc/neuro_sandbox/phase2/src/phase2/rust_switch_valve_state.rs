pub fn switch_valve_state(mode: i64, toggle: i64) -> i64 {
    if mode == 0 {
        return toggle & 1;
    }
    if mode == 2 {
        return 3;
    }
    1
}
