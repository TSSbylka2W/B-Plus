use super::float_domain::FloatInterval;
use bpc_parser::ast::BinaryOp;

fn bits_equal(left: f64, right: f64) -> bool {
    left.to_bits() == right.to_bits()
}

fn is_zero(value: f64) -> bool {
    value.to_bits() & 0x7fff_ffff_ffff_ffff == 0
}

fn positive_infinity(value: f64) -> bool {
    value.is_infinite() && value.is_sign_positive()
}

fn negative_infinity(value: f64) -> bool {
    value.is_infinite() && value.is_sign_negative()
}

fn empty_with(may_nan: bool, may_infinite: bool, may_zero: bool) -> FloatInterval {
    FloatInterval {
        lo: f64::INFINITY,
        hi: f64::NEG_INFINITY,
        may_nan,
        may_infinite,
        may_zero,
    }
}

fn finish(mut value: FloatInterval, may_zero: bool) -> FloatInterval {
    if !value.has_numeric() {
        value.may_zero = false;
        return value;
    }
    value.may_zero = may_zero && value.lo <= 0.0 && value.hi >= 0.0;
    value.may_infinite |= value.lo.is_infinite() || value.hi.is_infinite();
    value
}

impl FloatInterval {
    pub fn add(&self, other: &Self) -> Self {
        if let (Some(left), Some(right)) = (self.exact_value(), other.exact_value()) {
            return Self::from_f64(left + right);
        }
        let may_nan = self.may_nan || other.may_nan;
        if !self.has_numeric() || !other.has_numeric() {
            return empty_with(may_nan, self.may_infinite || other.may_infinite, false);
        }
        let mut result = Self::from_parts(self.lo + other.lo, self.hi + other.hi, may_nan);
        result.may_infinite |= self.may_infinite || other.may_infinite;
        finish(result, true)
    }

    pub fn subtract(&self, other: &Self) -> Self {
        if let (Some(left), Some(right)) = (self.exact_value(), other.exact_value()) {
            return Self::from_f64(left - right);
        }
        let may_nan = self.may_nan || other.may_nan;
        if !self.has_numeric() || !other.has_numeric() {
            return empty_with(may_nan, self.may_infinite || other.may_infinite, false);
        }
        let mut result = Self::from_parts(self.lo - other.hi, self.hi - other.lo, may_nan);
        result.may_infinite |= self.may_infinite || other.may_infinite;
        finish(result, true)
    }

    pub fn multiply(&self, other: &Self) -> Self {
        if let (Some(left), Some(right)) = (self.exact_value(), other.exact_value()) {
            return Self::from_f64(left * right);
        }
        let base_nan = self.may_nan || other.may_nan;
        if !self.has_numeric() || !other.has_numeric() {
            return empty_with(base_nan, self.may_infinite || other.may_infinite, false);
        }
        let self_inf = self.may_infinite || self.lo.is_infinite() || self.hi.is_infinite();
        let other_inf = other.may_infinite || other.lo.is_infinite() || other.hi.is_infinite();
        let may_nan =
            base_nan || (self.contains_zero() && other_inf) || (other.contains_zero() && self_inf);
        let products = [
            self.lo * other.lo,
            self.lo * other.hi,
            self.hi * other.lo,
            self.hi * other.hi,
        ];
        if products.iter().any(|value| value.is_nan()) {
            return Self::unknown();
        }
        let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let result = Self::from_parts(lo, hi, may_nan);
        let may_zero = self.contains_zero() || other.contains_zero();
        finish(result, may_zero)
    }

    pub fn divide(&self, other: &Self) -> Self {
        let base_nan = self.may_nan || other.may_nan;
        if let (Some(left), Some(right)) = (self.exact_value(), other.exact_value()) {
            return Self::from_f64(left / right);
        }
        if !self.has_numeric() || !other.has_numeric() {
            return empty_with(base_nan, self.may_infinite || other.may_infinite, false);
        }
        if other.contains_zero() {
            let may_nan = base_nan || self.contains_zero();
            return finish(
                Self::from_parts(f64::NEG_INFINITY, f64::INFINITY, may_nan),
                true,
            );
        }
        let quotients = [
            self.lo / other.lo,
            self.lo / other.hi,
            self.hi / other.lo,
            self.hi / other.hi,
        ];
        if quotients.iter().any(|value| value.is_nan()) {
            return Self::unknown();
        }
        let lo = quotients.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = quotients.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let may_zero = self.contains_zero() || is_zero(lo) && bits_equal(lo, hi);
        finish(Self::from_parts(lo, hi, base_nan), may_zero)
    }

    pub fn refine_compare(&self, op: BinaryOp, other: &Self) -> Self {
        let Some(c) = other.exact_value() else {
            return self.clone();
        };
        let mut next = self.clone();
        match op {
            BinaryOp::Less => {
                next.may_nan = false;
                if negative_infinity(c) {
                    return Self::empty();
                }
                next.hi = if positive_infinity(c) {
                    f64::MAX
                } else {
                    next.hi.min(c.next_down())
                };
            }
            BinaryOp::LessEqual => {
                next.may_nan = false;
                next.hi = next.hi.min(c);
            }
            BinaryOp::Greater => {
                next.may_nan = false;
                if positive_infinity(c) {
                    return Self::empty();
                }
                next.lo = if negative_infinity(c) {
                    -f64::MAX
                } else {
                    next.lo.max(c.next_up())
                };
            }
            BinaryOp::GreaterEqual => {
                next.may_nan = false;
                next.lo = next.lo.max(c);
            }
            BinaryOp::Equal => {
                next.may_nan = false;
                next = next.intersect(&Self::from_f64(c));
            }
            BinaryOp::NotEqual => {
                if is_zero(c) {
                    next.may_zero = false;
                } else if next.has_numeric() && bits_equal(next.lo, c) && bits_equal(next.hi, c) {
                    return Self::empty();
                }
            }
            _ => return next,
        }
        if !next.has_numeric() || next.lo > next.hi {
            return Self::empty();
        }
        next.may_infinite = next.lo.is_infinite() || next.hi.is_infinite();
        next.may_zero = next.may_zero && next.lo <= 0.0 && next.hi >= 0.0;
        next
    }
}
