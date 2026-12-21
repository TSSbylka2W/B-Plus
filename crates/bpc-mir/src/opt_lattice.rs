use crate::opt_range::Range;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Congruence {
    pub modulus: u64,
    pub remainder: u64,
}

impl Congruence {
    pub const fn top() -> Self {
        Self {
            modulus: 1,
            remainder: 0,
        }
    }
    pub fn new(modulus: u64, remainder: u64) -> Self {
        if modulus <= 1 {
            return Self::top();
        }
        Self {
            modulus,
            remainder: remainder % modulus,
        }
    }

    pub fn from_bits(bits: KnownBits) -> Self {
        let trailing = bits.zeros.trailing_ones();
        if trailing == 0 {
            return Self::top();
        }
        let shift = trailing.min(63);
        Self::new(1_u64 << shift, 0)
    }
    pub fn join(self, other: Self) -> Self {
        let divisor = gcd(self.modulus, other.modulus);
        if divisor <= 1 {
            return Self::top();
        }
        if self.remainder % divisor == other.remainder % divisor {
            Self {
                modulus: divisor,
                remainder: self.remainder % divisor,
            }
        } else {
            Self::top()
        }
    }

    pub fn meet(self, other: Self) -> Option<Self> {
        let divisor = gcd(self.modulus, other.modulus);
        if self.remainder % divisor != other.remainder % divisor {
            return None;
        }
        Some(if self.modulus >= other.modulus {
            self
        } else {
            other
        })
    }

    pub fn add(self, other: Self) -> Self {
        let divisor = gcd(self.modulus, other.modulus);
        if divisor <= 1 {
            return Self::top();
        }
        let remainder = (u128::from(self.remainder % divisor)
            + u128::from(other.remainder % divisor))
            % u128::from(divisor);
        Self {
            modulus: divisor,
            remainder: u64::try_from(remainder).unwrap_or(0),
        }
    }

    pub fn subtract(self, other: Self) -> Self {
        let divisor = gcd(self.modulus, other.modulus);
        if divisor <= 1 {
            return Self::top();
        }
        let left = self.remainder % divisor;
        let right = other.remainder % divisor;
        Self {
            modulus: divisor,
            remainder: (left + divisor - right) % divisor,
        }
    }

    pub fn multiply(self, other: Self) -> Self {
        let divisor = gcd(self.modulus, other.modulus);
        if divisor <= 1 {
            return Self::top();
        }
        let product = (u128::from(self.remainder % divisor)
            * u128::from(other.remainder % divisor))
            % u128::from(divisor);
        Self {
            modulus: divisor,
            remainder: u64::try_from(product).unwrap_or(0),
        }
    }

    pub fn scale(self, factor: i64) -> Self {
        let magnitude = factor.unsigned_abs();
        if magnitude == 0 || self.modulus <= 1 {
            return Self::top();
        }
        let target = u128::from(self.modulus) * u128::from(magnitude);
        let Ok(modulus) = u64::try_from(target) else {
            let reduced = (i128::from(factor) * i128::from(self.remainder))
                .rem_euclid(i128::from(self.modulus));
            let remainder = u64::try_from(reduced).unwrap_or(0);
            return Self::new(self.modulus, remainder);
        };
        let signed = i128::from(factor) * i128::from(self.remainder);
        let remainder = signed.rem_euclid(i128::from(modulus));
        let remainder = u64::try_from(remainder).unwrap_or(0);
        Self::new(modulus, remainder)
    }

    pub fn negate(self) -> Self {
        if self.modulus <= 1 {
            return Self::top();
        }
        Self {
            modulus: self.modulus,
            remainder: (self.modulus - self.remainder % self.modulus) % self.modulus,
        }
    }

    pub fn contradicts(self, other: Self) -> bool {
        let divisor = gcd(self.modulus, other.modulus);
        divisor > 1 && self.remainder % divisor != other.remainder % divisor
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KnownBits {
    pub zeros: u64,
    pub ones: u64,
}

impl KnownBits {
    pub const fn top() -> Self {
        Self { zeros: 0, ones: 0 }
    }

    pub const fn constant(value: u64) -> Self {
        Self {
            zeros: !value,
            ones: value,
        }
    }

    pub fn join(self, other: Self) -> Self {
        Self {
            zeros: self.zeros & other.zeros,
            ones: self.ones & other.ones,
        }
    }

    pub fn meet(self, other: Self) -> Option<Self> {
        let zeros = self.zeros | other.zeros;
        let ones = self.ones | other.ones;
        if zeros & ones != 0 {
            return None;
        }
        Some(Self { zeros, ones })
    }

    pub fn conflicts(self, other: Self) -> bool {
        (self.ones & other.zeros) | (self.zeros & other.ones) != 0
    }

    pub fn exact(self) -> Option<u64> {
        if self.zeros | self.ones == u64::MAX {
            Some(self.ones)
        } else {
            None
        }
    }

    pub fn is_zero(self) -> bool {
        self.ones == 0 && self.zeros == u64::MAX
    }

    pub fn from_range(range: Range) -> Self {
        if range.lo == range.hi {
            return Self::constant(range.lo.cast_unsigned());
        }
        if range.lo < 0 || range.hi < 0 {
            return Self::top();
        }
        let high = range.hi.cast_unsigned();
        let leading = high.leading_zeros();
        let shift = 64 - leading;
        let mask = if shift == 0 { 0 } else { !0_u64 << shift };
        Self {
            zeros: mask,
            ones: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fact {
    pub range: Range,
    pub congruence: Congruence,
    pub bits: KnownBits,
}

impl Fact {
    pub const fn top() -> Self {
        Self {
            range: Range::top(),
            congruence: Congruence::top(),
            bits: KnownBits::top(),
        }
    }

    pub fn constant_bits(value: u64) -> Self {
        let bits = KnownBits::constant(value);
        Self {
            range: Range::constant(value.cast_signed()),
            congruence: Congruence::from_bits(bits),
            bits,
        }
    }

    pub fn from_range(range: Range) -> Self {
        let bits = KnownBits::from_range(range);
        Self {
            range,
            congruence: Congruence::from_bits(bits),
            bits,
        }
    }

    pub fn join(self, other: Self) -> Self {
        let range = self.range.union(other.range);
        let congruence = self.congruence.join(other.congruence);
        let bits = self.bits.join(other.bits);
        Self {
            range,
            congruence,
            bits,
        }
    }

    pub fn refine_range(self, range: Range) -> Self {
        let range = Range {
            lo: self.range.lo.max(range.lo),
            hi: self.range.hi.min(range.hi),
        };
        if range.lo > range.hi {
            return self;
        }
        let derived = KnownBits::from_range(range);
        let bits = self.bits.meet(derived).unwrap_or(derived);
        let derived_congruence = Congruence::from_bits(bits);
        let congruence = self
            .congruence
            .meet(derived_congruence)
            .unwrap_or(derived_congruence);
        Self {
            range,
            congruence,
            bits,
        }
    }

    pub fn exact(self) -> Option<u64> {
        if self.range.lo == self.range.hi {
            return Some(self.range.lo.cast_unsigned());
        }
        self.bits.exact()
    }
    pub fn truth(self) -> Option<bool> {
        if let Some(value) = self.exact() {
            return Some(value != 0);
        }
        if self.bits.ones != 0 || self.range.lo > 0 || self.range.hi < 0 {
            return Some(true);
        }
        if self.bits.is_zero() || (self.range.lo == 0 && self.range.hi == 0) {
            return Some(false);
        }
        None
    }
}

pub fn gcd(left: u64, right: u64) -> u64 {
    let mut a = left;
    let mut b = right;
    while b != 0 {
        let rem = a % b;
        a = b;
        b = rem;
    }
    a
}
