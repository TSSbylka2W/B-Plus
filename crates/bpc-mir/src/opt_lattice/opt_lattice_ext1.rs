use super::{Congruence, Fact, KnownBits, Range};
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
