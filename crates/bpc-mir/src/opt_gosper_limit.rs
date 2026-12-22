use crate::opt_gosper::{BOUND, Shape, Update};

const COUNT_CAP: i64 = 1_000_000_000;

pub fn max_safe_count(shape: &Shape) -> Option<i64> {
    match shape.update {
        Update::Sum { shift, ratio, .. } => sum_limit(shift, ratio),
        Update::Affine { ratio, add } => affine_limit(ratio, add),
    }
}

fn sum_limit(shift: i64, ratio: i64) -> Option<i64> {
    let limit = i128::from(BOUND);
    let max = i128::from(i64::MAX);
    let abs_ratio = i128::from(ratio).abs();
    if abs_ratio <= 1 {
        return Some(COUNT_CAP);
    }
    let abs_shift = i128::from(shift).abs();
    for count in (1..=64_i64).rev() {
        let Some(power) = checked_power(abs_ratio, count, max) else {
            continue;
        };
        if limit * abs_shift * power * 2 / abs_ratio <= max {
            return Some(count);
        }
    }
    None
}

fn affine_limit(ratio: i64, add: i64) -> Option<i64> {
    let limit = i128::from(BOUND);
    let max = i128::from(i64::MAX);
    let abs_ratio = i128::from(ratio).abs();
    let abs_add = i128::from(add).abs();
    if abs_ratio == 1 {
        let step = abs_add.max(1);
        let allowed = (max - limit) / step;
        if allowed < 1 {
            return None;
        }
        return i64::try_from(allowed.min(i128::from(COUNT_CAP))).ok();
    }
    for count in (1..=64_i64).rev() {
        let Some(power) = checked_power(abs_ratio, count, max) else {
            continue;
        };
        let factor = if abs_ratio == 0 {
            1
        } else {
            (power * 2) / abs_ratio
        };
        if limit * power + abs_add * factor <= max {
            return Some(count);
        }
    }
    None
}

fn checked_power(base: i128, exponent: i64, max: i128) -> Option<i128> {
    let mut value = 1_i128;
    for _ in 0..exponent {
        value = value.checked_mul(base)?;
        if value > max {
            return None;
        }
    }
    Some(value)
}
