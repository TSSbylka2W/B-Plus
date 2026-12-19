use bpc_resolver::DefId;
use bpc_typecheck::{IntKind, Ty};
use std::cmp::Ordering;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Bound {
    NegInf,
    Const(i128),
    Len(DefId, i128),
    PosInf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Interval {
    pub lo: Bound,
    pub hi: Bound,
}

impl Interval {
    pub const fn unknown() -> Self {
        Self {
            lo: Bound::NegInf,
            hi: Bound::PosInf,
        }
    }

    pub const fn constant(value: i128) -> Self {
        Self {
            lo: Bound::Const(value),
            hi: Bound::Const(value),
        }
    }

    pub fn from_type(ty: &Ty) -> Self {
        match ty {
            Ty::Int(kind) => {
                let (lo, hi) = int_range(*kind);
                Self {
                    lo: Bound::Const(lo),
                    hi: Bound::Const(hi),
                }
            }
            _ => Self::unknown(),
        }
    }

    pub const fn const_lo(&self) -> Option<i128> {
        match self.lo {
            Bound::Const(value) => Some(value),
            _ => None,
        }
    }

    pub const fn const_hi(&self) -> Option<i128> {
        match self.hi {
            Bound::Const(value) => Some(value),
            _ => None,
        }
    }

    pub fn contains_zero(&self) -> bool {
        if matches!(self.lo, Bound::Const(lo) if lo > 0) {
            return false;
        }
        if matches!(self.hi, Bound::Const(hi) if hi < 0) {
            return false;
        }
        true
    }

    pub fn join(&self, other: &Self) -> Self {
        Self {
            lo: join_lower(&self.lo, &other.lo),
            hi: join_upper(&self.hi, &other.hi),
        }
    }

    pub fn intersect(&self, other: &Self) -> Self {
        Self {
            lo: max_lo(&self.lo, &other.lo),
            hi: min_hi(&self.hi, &other.hi),
        }
    }
}

pub fn int_range(kind: IntKind) -> (i128, i128) {
    match kind {
        IntKind::I8 => (-128, 127),
        IntKind::I16 => (-32_768, 32_767),
        IntKind::I32 => (-2_147_483_648, 2_147_483_647),
        IntKind::I64 => (-9_223_372_036_854_775_808, 9_223_372_036_854_775_807),
        IntKind::U8 => (0, 255),
        IntKind::U16 | IntKind::BeU16 => (0, 65_535),
        IntKind::U32 | IntKind::BeU32 => (0, 4_294_967_295),
        IntKind::U64 | IntKind::BeU64 => (0, 18_446_744_073_709_551_615),
    }
}

pub fn bound_cmp(left: &Bound, right: &Bound) -> Option<Ordering> {
    match (left, right) {
        (Bound::NegInf, Bound::NegInf) | (Bound::PosInf, Bound::PosInf) => Some(Ordering::Equal),
        (Bound::NegInf, _) | (_, Bound::PosInf) => Some(Ordering::Less),
        (Bound::PosInf, _) | (_, Bound::NegInf) => Some(Ordering::Greater),
        (Bound::Const(a), Bound::Const(b)) => Some(a.cmp(b)),
        (Bound::Len(a, ao), Bound::Len(b, bo)) if a == b => Some(ao.cmp(bo)),
        _ => None,
    }
}

pub fn max_lo(left: &Bound, right: &Bound) -> Bound {
    match bound_cmp(left, right) {
        Some(Ordering::Less) => right.clone(),
        Some(Ordering::Equal | Ordering::Greater) => left.clone(),
        None => match (left, right) {
            (_, Bound::Len(..)) => right.clone(),
            (Bound::Len(..), _) => left.clone(),
            _ => Bound::NegInf,
        },
    }
}

pub fn min_hi(left: &Bound, right: &Bound) -> Bound {
    match bound_cmp(left, right) {
        Some(Ordering::Greater) => right.clone(),
        Some(Ordering::Equal | Ordering::Less) => left.clone(),
        None => match (left, right) {
            (_, Bound::Len(..)) => right.clone(),
            (Bound::Len(..), _) => left.clone(),
            _ => Bound::PosInf,
        },
    }
}

pub fn join_lower(left: &Bound, right: &Bound) -> Bound {
    match bound_cmp(left, right) {
        Some(Ordering::Less) => left.clone(),
        Some(Ordering::Equal | Ordering::Greater) => right.clone(),
        None => Bound::NegInf,
    }
}

pub fn join_upper(left: &Bound, right: &Bound) -> Bound {
    match bound_cmp(left, right) {
        Some(Ordering::Greater) => left.clone(),
        Some(Ordering::Equal | Ordering::Less) => right.clone(),
        None => Bound::PosInf,
    }
}

pub fn add_const(bound: &Bound, delta: i128) -> Option<Bound> {
    match bound {
        Bound::Const(value) => Some(Bound::Const(value.saturating_add(delta))),
        Bound::Len(key, offset) => Some(Bound::Len(*key, offset.saturating_add(delta))),
        Bound::NegInf | Bound::PosInf => None,
    }
}

pub fn add_interval(left: &Interval, right: &Interval) -> Option<Interval> {
    let lo = add_bound(&left.lo, &right.lo)?;
    let hi = add_bound(&left.hi, &right.hi)?;
    Some(Interval { lo, hi })
}

fn add_bound(left: &Bound, right: &Bound) -> Option<Bound> {
    match (left, right) {
        (Bound::Const(a), Bound::Const(b)) => Some(Bound::Const(a.saturating_add(*b))),
        (Bound::Len(key, off), Bound::Const(v)) | (Bound::Const(v), Bound::Len(key, off)) => {
            Some(Bound::Len(*key, off.saturating_add(*v)))
        }
        _ => None,
    }
}

pub fn sub_interval(left: &Interval, right: &Interval) -> Option<Interval> {
    let negated = Interval {
        lo: neg_bound(&right.hi)?,
        hi: neg_bound(&right.lo)?,
    };
    add_interval(left, &negated)
}

fn neg_bound(bound: &Bound) -> Option<Bound> {
    match bound {
        Bound::Const(value) => Some(Bound::Const(value.saturating_neg())),
        Bound::NegInf => Some(Bound::PosInf),
        Bound::PosInf => Some(Bound::NegInf),
        Bound::Len(_, _) => None,
    }
}

pub fn mul_interval(left: &Interval, right: &Interval) -> Option<Interval> {
    let a = left.const_lo()?;
    let b = left.const_hi()?;
    let c = right.const_lo()?;
    let d = right.const_hi()?;
    let values = [
        a.saturating_mul(c),
        a.saturating_mul(d),
        b.saturating_mul(c),
        b.saturating_mul(d),
    ];
    Some(Interval {
        lo: Bound::Const(values.iter().min().copied()?),
        hi: Bound::Const(values.iter().max().copied()?),
    })
}

pub fn div_interval(left: &Interval, right: &Interval) -> Option<Interval> {
    let a = left.const_lo()?;
    let b = left.const_hi()?;
    let c = right.const_lo()?;
    let d = right.const_hi()?;
    if c <= 0 && d >= 0 {
        return None;
    }
    let values = [a / c, a / d, b / c, b / d];
    Some(Interval {
        lo: Bound::Const(values.iter().min().copied()?),
        hi: Bound::Const(values.iter().max().copied()?),
    })
}

pub fn rem_interval(left: &Interval, right: &Interval) -> Option<Interval> {
    let a = left.const_lo()?;
    let b = left.const_hi()?;
    let c = right.const_lo()?;
    let d = right.const_hi()?;
    if c <= 0 && d >= 0 {
        return None;
    }
    if a == b && c == d {
        return Some(Interval::constant(a % c));
    }
    let max_abs = c.unsigned_abs().max(d.unsigned_abs()).saturating_sub(1);
    let max_rem = i128::try_from(max_abs).unwrap_or(i128::MAX);
    let lo = if a >= 0 { 0 } else { -max_rem };
    let hi = if b >= 0 { max_rem } else { 0 };
    Some(Interval {
        lo: Bound::Const(lo),
        hi: Bound::Const(hi),
    })
}

pub fn clamp_interval(interval: Interval, ty: &Ty) -> Interval {
    let Ty::Int(kind) = ty else {
        return interval;
    };
    let (min, max) = int_range(*kind);
    let lo = interval
        .const_lo()
        .map_or_else(|| interval.lo.clone(), |value| Bound::Const(value.max(min)));
    let hi = interval
        .const_hi()
        .map_or_else(|| interval.hi.clone(), |value| Bound::Const(value.min(max)));
    Interval { lo, hi }
}

pub fn fits_interval(interval: &Interval, ty: &Ty) -> bool {
    let Ty::Int(kind) = ty else {
        return true;
    };
    let (min, max) = int_range(*kind);
    let lo_ok = match &interval.lo {
        Bound::Const(value) => *value >= min,
        Bound::Len(_, _) => min <= 0,
        Bound::NegInf | Bound::PosInf => false,
    };
    let hi_ok = match &interval.hi {
        Bound::Const(value) => *value <= max,
        Bound::Len(_, _) => max >= 0,
        Bound::NegInf | Bound::PosInf => false,
    };
    lo_ok && hi_ok
}

pub use super::domain_types::*;
