pub fn step_lamp_machine(mode: i64, event: i64) -> i64 {
    let bit: i64 = event & 1;
    if mode == 0 {
        return 1 + bit;
    }
    if mode == 1 {
        return 2 - bit;
    }
    if mode == 2 {
        return 3;
    }
    bit
}
