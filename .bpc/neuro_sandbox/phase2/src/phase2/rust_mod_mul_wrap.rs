pub fn mod_mul_wrap(value: i64, modulus: i64) -> i64 {
    let trimmed: i64 = modulus & 255;
    let base: i64 = trimmed + 1;
    let reduced: i64 = value % base;
    let square: i64 = reduced * reduced;
    if modulus == 0 {
        return 0;
    }
    square % base
}
