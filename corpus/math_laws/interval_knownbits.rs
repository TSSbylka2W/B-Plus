#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Interval {
    pub low: i64,
    pub high: i64,
}

impl Interval {
    pub fn new(low: i64, high: i64) -> Self {
        Self { low: low.min(high), high: low.max(high) }
    }

    pub fn intersect(self, other: Self) -> Option<Self> {
        let low = self.low.max(other.low);
        let high = self.high.min(other.high);
        (low <= high).then_some(Self { low, high })
    }

    pub fn add(self, other: Self) -> Option<Self> {
        let low = self.low.checked_add(other.low)?;
        let high = self.high.checked_add(other.high)?;
        Some(Self { low, high })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KnownBits {
    pub zero: u64,
    pub one: u64,
}

impl KnownBits {
    pub fn unknown() -> Self {
        Self { zero: 0, one: 0 }
    }

    pub fn from_mask(mask: u64, value: u64) -> Self {
        Self { zero: !mask, one: mask & value }
    }

    pub fn intersect(self, other: Self) -> Self {
        Self { zero: self.zero | other.zero, one: self.one | other.one }
    }

    pub fn power_of_two_known(interval: Interval) -> bool {
        interval.low >= 0 && interval.high >= 0
    }
}

pub fn safe_div_pow2(interval: Interval, shift: u32) -> i64 {
    if KnownBits::power_of_two_known(interval) && shift < 63 {
        interval.high >> shift
    } else {
        interval.high
    }
}
