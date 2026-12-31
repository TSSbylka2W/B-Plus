pub fn unpack_low_field(packed: i64, offset: i64) -> i64 {
    let shift: i64 = offset & 15;
    let shifted: i64 = packed >> shift;
    shifted & 63
}
