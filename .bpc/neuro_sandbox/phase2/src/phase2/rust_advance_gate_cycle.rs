pub fn advance_gate_cycle(mode: i64, slip: i64) -> i64 {
    if mode == 0 {
        return 1;
    }
    if mode == 2 {
        return 3;
    }
    slip & 1
}
