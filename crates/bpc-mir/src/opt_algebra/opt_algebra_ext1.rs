use super::Range;
pub fn shift_amount(value: u64) -> u32 {
    u32::try_from(value & 63).unwrap_or(0)
}

pub fn fits_roundtrip(range: Range, amount: u32) -> bool {
    if amount == 0 {
        return true;
    }
    let Some(limit) = 1_i64.checked_shl(63 - amount) else {
        return false;
    };
    let low = limit.wrapping_neg();
    let high = limit.wrapping_sub(1);
    range.lo >= low && range.hi <= high
}
