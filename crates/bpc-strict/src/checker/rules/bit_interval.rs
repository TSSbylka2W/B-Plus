use super::domain::{Interval, max_lo, mul_interval};
use bpc_parser::ast::BinaryOp;

pub(super) fn eval_bitwise(op: BinaryOp, left: &Interval, right: &Interval) -> Option<Interval> {
    match op {
        BinaryOp::BitAnd => bit_and(left, right),
        BinaryOp::BitOr => bit_or(left, right),
        BinaryOp::BitXor => bit_xor(left, right),
        BinaryOp::ShiftLeft => shift_left(left, right),
        BinaryOp::ShiftRight => shift_right(left, right),
        _ => None,
    }
}

pub(super) fn cover_bits(value: i128) -> Option<i128> {
    if value < 0 {
        return None;
    }
    let mut mask = value;
    let mut shift = 1_i32;
    while shift < 128 {
        mask |= mask >> shift;
        shift <<= 1;
    }
    Some(mask)
}

fn exact(interval: &Interval) -> Option<i128> {
    match (interval.const_lo(), interval.const_hi()) {
        (Some(lo), Some(hi)) if lo == hi => Some(lo),
        _ => None,
    }
}

fn nonnegative(interval: &Interval) -> bool {
    interval.const_lo().is_some_and(|lo| lo >= 0)
}

fn bit_and(left: &Interval, right: &Interval) -> Option<Interval> {
    if let (Some(a), Some(b)) = (exact(left), exact(right)) {
        return Some(Interval::constant(a & b));
    }
    if let Some(mask) = exact(right)
        && mask >= 0
    {
        return Some(and_mask(mask, left));
    }
    if let Some(mask) = exact(left)
        && mask >= 0
    {
        return Some(and_mask(mask, right));
    }
    if nonnegative(left) && nonnegative(right) {
        let hi = match (left.const_hi(), right.const_hi()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            _ => None,
        }?;
        return Some(Interval {
            lo: super::domain::Bound::Const(0),
            hi: super::domain::Bound::Const(hi),
        });
    }
    None
}

fn and_mask(mask: i128, other: &Interval) -> Interval {
    let hi = if nonnegative(other) {
        other.const_hi().map_or(mask, |hi| hi.min(mask))
    } else {
        mask
    };
    Interval {
        lo: super::domain::Bound::Const(0),
        hi: super::domain::Bound::Const(hi),
    }
}

fn bit_or(left: &Interval, right: &Interval) -> Option<Interval> {
    if let (Some(a), Some(b)) = (exact(left), exact(right)) {
        return Some(Interval::constant(a | b));
    }
    if !(nonnegative(left) && nonnegative(right)) {
        return None;
    }
    let lo = max_lo(&left.lo, &right.lo);
    let hi = match (left.const_hi(), right.const_hi()) {
        (Some(a), Some(b)) => super::domain::Bound::Const(cover_bits(a.max(b))?),
        _ => return None,
    };
    Some(Interval { lo, hi })
}

fn bit_xor(left: &Interval, right: &Interval) -> Option<Interval> {
    if let (Some(a), Some(b)) = (exact(left), exact(right)) {
        return Some(Interval::constant(a ^ b));
    }
    if !(nonnegative(left) && nonnegative(right)) {
        return None;
    }
    let hi = match (left.const_hi(), right.const_hi()) {
        (Some(a), Some(b)) => super::domain::Bound::Const(cover_bits(a.max(b))?),
        _ => return None,
    };
    Some(Interval {
        lo: super::domain::Bound::Const(0),
        hi,
    })
}

fn shift_left(left: &Interval, right: &Interval) -> Option<Interval> {
    if let (Some(value), Some(shift)) = (exact(left), exact(right)) {
        if !(0..127).contains(&shift) {
            return None;
        }
        let factor = 1_i128.checked_shl(u32::try_from(shift).ok()?)?;
        return value.checked_mul(factor).map(Interval::constant);
    }
    let low = right.const_lo()?;
    let high = right.const_hi()?;
    if low < 0 || high >= 127 {
        return None;
    }
    let factor_lo = 1_i128.checked_shl(u32::try_from(low).ok()?)?;
    let factor_hi = 1_i128.checked_shl(u32::try_from(high).ok()?)?;
    let factors = Interval {
        lo: super::domain::Bound::Const(factor_lo),
        hi: super::domain::Bound::Const(factor_hi),
    };
    mul_interval(left, &factors)
}

fn shift_right(left: &Interval, right: &Interval) -> Option<Interval> {
    let low = right.const_lo()?;
    let high = right.const_hi()?;
    if low < 0 {
        return None;
    }
    let (Some(lo), Some(hi)) = (left.const_lo(), left.const_hi()) else {
        return None;
    };
    let max_shift = high.min(127);
    let min_shift = low.min(127);
    Some(Interval {
        lo: super::domain::Bound::Const(lo >> u32::try_from(max_shift).ok()?),
        hi: super::domain::Bound::Const(hi >> u32::try_from(min_shift).ok()?),
    })
}
