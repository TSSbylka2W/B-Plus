#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Interval {
    pub lo: i64,
    pub hi: i64,
}

impl Interval {
    pub fn new(lo: i64, hi: i64) -> Self {
        Self { lo: lo.min(hi), hi: lo.max(hi) }
    }

    pub fn intersect(self, other: Self) -> Option<Self> {
        let lo = self.lo.max(other.lo);
        let hi = self.hi.min(other.hi);
        (lo <= hi).then_some(Self { lo, hi })
    }

    pub fn add_bounds(self, other: Self) -> Option<Self> {
        let lo = self.lo.checked_add(other.lo)?;
        let hi = self.hi.checked_add(other.hi)?;
        Some(Self { lo, hi })
    }

    pub fn mul_bounds(self, other: Self) -> Option<Self> {
        let candidates = [
            self.lo.checked_mul(other.lo)?,
            self.lo.checked_mul(other.hi)?,
            self.hi.checked_mul(other.lo)?,
            self.hi.checked_mul(other.hi)?,
        ];
        let lo = candidates.iter().copied().min()?;
        let hi = candidates.iter().copied().max()?;
        Some(Self { lo, hi })
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct KnownBits {
    pub zero: u64,
    pub one: u64,
}

impl KnownBits {
    pub fn join(self, other: Self) -> Self {
        let known = (self.zero | self.one) & (other.zero | other.one);
        let ones = self.one & other.one;
        Self { zero: known & !ones, one: ones }
    }

    pub fn known_nonzero(self) -> bool {
        self.one != 0
    }

    pub fn mask_proves_range(self, mask: u64) -> bool {
        (self.zero & !mask) == !mask
    }
}

pub fn add_cannot_overflow(left: Interval, right: Interval) -> bool {
    left.add_bounds(right).is_some()
}

pub fn multiply_cannot_overflow(left: Interval, right: Interval) -> bool {
    left.mul_bounds(right).is_some()
}

pub fn shift_amount_safe(shift: u32, width: u32) -> bool {
    shift < width
}

pub fn divide_by_power_of_two(value: i64, interval: Interval, shift: u32) -> i64 {
    if interval.lo >= 0 && shift_amount_safe(shift, 64) {
        value >> shift
    } else {
        value
    }
}
