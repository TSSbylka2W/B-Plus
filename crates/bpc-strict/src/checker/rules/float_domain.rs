use super::domain::{Bound, Interval};
use bpc_typecheck::Ty;

#[derive(Clone, Debug)]
pub struct FloatInterval {
    pub lo: f64,
    pub hi: f64,
    pub may_nan: bool,
    pub may_infinite: bool,
    pub may_zero: bool,
}

fn bits_equal(left: f64, right: f64) -> bool {
    left.to_bits() == right.to_bits()
}

fn is_zero(value: f64) -> bool {
    value.to_bits().trailing_zeros() >= 63
}

fn clean(value: f64) -> f64 {
    if is_zero(value) { 0.0 } else { value }
}

fn bounded(lo: f64, hi: f64) -> bool {
    !lo.is_nan() && !hi.is_nan() && lo <= hi
}

fn crosses_zero(lo: f64, hi: f64, may_zero: bool) -> bool {
    may_zero && bounded(lo, hi) && lo <= 0.0 && hi >= 0.0
}

impl PartialEq for FloatInterval {
    fn eq(&self, other: &Self) -> bool {
        bits_equal(self.lo, other.lo)
            && bits_equal(self.hi, other.hi)
            && self.may_nan == other.may_nan
            && self.may_infinite == other.may_infinite
            && self.may_zero == other.may_zero
    }
}

impl Eq for FloatInterval {}

fn approx_f64(value: i128) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(if value < 0 {
        f64::NEG_INFINITY
    } else {
        f64::INFINITY
    })
}

fn approx_gt_int(approx: f64, value: i128) -> bool {
    format!("{approx:.0}")
        .parse::<i128>()
        .map_or(approx > 0.0, |back| back > value)
}

fn approx_lt_int(approx: f64, value: i128) -> bool {
    format!("{approx:.0}")
        .parse::<i128>()
        .map_or(approx < 0.0, |back| back < value)
}

impl FloatInterval {
    pub fn unknown() -> Self {
        Self {
            lo: f64::NEG_INFINITY,
            hi: f64::INFINITY,
            may_nan: true,
            may_infinite: true,
            may_zero: true,
        }
    }

    pub fn empty() -> Self {
        Self {
            lo: f64::INFINITY,
            hi: f64::NEG_INFINITY,
            may_nan: false,
            may_infinite: false,
            may_zero: false,
        }
    }

    pub fn from_parts(lo: f64, hi: f64, may_nan: bool) -> Self {
        if lo.is_nan() || hi.is_nan() {
            return Self::unknown();
        }
        let lo = clean(lo);
        let hi = clean(hi);
        let numeric = bounded(lo, hi);
        Self {
            lo,
            hi,
            may_nan,
            may_infinite: numeric && (lo.is_infinite() || hi.is_infinite()),
            may_zero: numeric && lo <= 0.0 && hi >= 0.0,
        }
    }

    pub fn from_f64(value: f64) -> Self {
        if value.is_nan() {
            return Self {
                lo: f64::INFINITY,
                hi: f64::NEG_INFINITY,
                may_nan: true,
                may_infinite: false,
                may_zero: false,
            };
        }
        Self::from_parts(value, value, false)
    }

    pub fn from_type(ty: &Ty) -> Self {
        if matches!(ty, Ty::F32 | Ty::F64) {
            Self::unknown()
        } else {
            Self::empty()
        }
    }

    fn lower_bound(bound: &Bound) -> f64 {
        match bound {
            Bound::Const(value) => {
                let approx = approx_f64(*value);
                if approx_gt_int(approx, *value) {
                    approx.next_down()
                } else {
                    approx
                }
            }
            Bound::Len(_, _) | Bound::NegInf => f64::NEG_INFINITY,
            Bound::PosInf => f64::INFINITY,
        }
    }

    fn upper_bound(bound: &Bound) -> f64 {
        match bound {
            Bound::Const(value) => {
                let approx = approx_f64(*value);
                if approx_lt_int(approx, *value) {
                    approx.next_up()
                } else {
                    approx
                }
            }
            Bound::Len(_, _) | Bound::PosInf => f64::INFINITY,
            Bound::NegInf => f64::NEG_INFINITY,
        }
    }

    pub fn from_int_interval(interval: &Interval) -> Self {
        Self::from_parts(
            Self::lower_bound(&interval.lo),
            Self::upper_bound(&interval.hi),
            false,
        )
    }

    pub const fn has_numeric(&self) -> bool {
        self.lo <= self.hi
    }

    pub fn exact_value(&self) -> Option<f64> {
        (!self.may_nan && self.has_numeric() && bits_equal(self.lo, self.hi)).then_some(self.lo)
    }

    pub fn contains_zero(&self) -> bool {
        crosses_zero(self.lo, self.hi, self.may_zero)
    }

    pub fn definitely_zero(&self) -> bool {
        !self.may_nan
            && !self.may_infinite
            && self.has_numeric()
            && is_zero(self.lo)
            && is_zero(self.hi)
    }

    pub fn may_be_nonfinite(&self) -> bool {
        if !self.has_numeric() {
            return self.may_nan || self.may_infinite;
        }
        self.may_nan || self.may_infinite || self.lo.is_infinite() || self.hi.is_infinite()
    }

    pub fn definitely_nonfinite(&self) -> bool {
        if !self.has_numeric() {
            return self.may_nan;
        }
        if self.lo.is_finite() || self.hi.is_finite() {
            return false;
        }
        bits_equal(self.lo, self.hi)
    }

    pub fn join(&self, other: &Self) -> Self {
        let may_nan = self.may_nan || other.may_nan;
        let may_infinite = self.may_infinite || other.may_infinite;
        let may_zero = self.contains_zero() || other.contains_zero();
        let (lo, hi) = match (self.has_numeric(), other.has_numeric()) {
            (true, true) => (clean(self.lo.min(other.lo)), clean(self.hi.max(other.hi))),
            (true, false) => (self.lo, self.hi),
            (false, true) => (other.lo, other.hi),
            (false, false) => (f64::INFINITY, f64::NEG_INFINITY),
        };
        Self {
            lo,
            hi,
            may_nan,
            may_infinite: may_infinite || (lo <= hi && (lo.is_infinite() || hi.is_infinite())),
            may_zero,
        }
    }

    pub fn intersect(&self, other: &Self) -> Self {
        if !self.has_numeric() || !other.has_numeric() {
            return Self::empty();
        }
        let lo = clean(self.lo.max(other.lo));
        let hi = clean(self.hi.min(other.hi));
        if lo > hi {
            return Self {
                lo: f64::INFINITY,
                hi: f64::NEG_INFINITY,
                may_nan: self.may_nan && other.may_nan,
                may_infinite: false,
                may_zero: false,
            };
        }
        Self {
            lo,
            hi,
            may_nan: self.may_nan && other.may_nan,
            may_infinite: (self.may_infinite || lo.is_infinite())
                && (other.may_infinite || other.lo.is_infinite()),
            may_zero: self.contains_zero() && other.contains_zero(),
        }
    }

    pub fn negate(&self) -> Self {
        if !self.has_numeric() {
            return self.clone();
        }
        Self {
            lo: clean(-self.hi),
            hi: clean(-self.lo),
            may_nan: self.may_nan,
            may_infinite: self.may_infinite,
            may_zero: self.may_zero,
        }
    }

    pub fn narrow_for_type(self, ty: &Ty) -> Self {
        if !matches!(ty, Ty::F32) || !self.has_numeric() {
            return self;
        }
        let limit = f64::from(f32::MAX);
        let map = |value: f64| {
            if value > limit {
                f64::INFINITY
            } else if value < -limit {
                f64::NEG_INFINITY
            } else {
                value
            }
        };
        let lo = map(self.lo);
        let hi = map(self.hi);
        let mut narrowed = Self::from_parts(lo, hi, self.may_nan);
        narrowed.may_infinite |= self.may_infinite;
        narrowed.may_zero = self.may_zero && narrowed.lo <= 0.0 && narrowed.hi >= 0.0;
        narrowed
    }
}

#[cfg(test)]
mod tests {
    use super::FloatInterval;

    #[test]
    fn arithmetic_and_join_are_consistent() {
        let left = FloatInterval::from_f64(2.0);
        let right = FloatInterval::from_f64(4.0);
        assert_eq!(left.add(&right).exact_value(), Some(6.0));
        assert_eq!(left.divide(&right).exact_value(), Some(0.5));
        let zero = FloatInterval::from_f64(0.0);
        assert!(zero.definitely_zero());
        let bad = left.divide(&zero);
        assert!(bad.may_be_nonfinite() || bad.may_nan);
        let wide = left.join(&right);
        assert!(wide.lo <= 2.0 && wide.hi >= 4.0);
    }
}
