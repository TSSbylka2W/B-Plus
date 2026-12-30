#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Dual {
    pub value: i64,
    pub slope: i64,
}

impl Dual {
    pub const fn new(value: i64, slope: i64) -> Self {
        Self { value, slope }
    }

    pub const fn constant(value: i64) -> Self {
        Self { value, slope: 0 }
    }

    pub const fn variable(value: i64) -> Self {
        Self { value, slope: 1 }
    }

    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        Self {
            value: self.value.saturating_add(other.value),
            slope: self.slope.saturating_add(other.slope),
        }
    }

    #[must_use]
    pub fn minus(self, other: Self) -> Self {
        Self {
            value: self.value.saturating_sub(other.value),
            slope: self.slope.saturating_sub(other.slope),
        }
    }

    #[must_use]
    pub fn scale(self, factor: i64) -> Self {
        Self {
            value: self.value.saturating_mul(factor),
            slope: self.slope.saturating_mul(factor),
        }
    }

    #[must_use]
    pub fn times(self, other: Self) -> Self {
        let value = self.value.saturating_mul(other.value);
        let first = self.value.saturating_mul(other.slope);
        let second = self.slope.saturating_mul(other.value);
        Self {
            value,
            slope: first.saturating_add(second),
        }
    }

    pub fn spike_reached(self) -> bool {
        self.value >= 0
    }
}

pub fn lif_threshold_margin(potential: Dual, threshold: Dual) -> Dual {
    potential.minus(threshold)
}

pub fn threshold_margin(potential: i16, threshold: i16) -> Dual {
    let value = i64::from(potential).saturating_sub(i64::from(threshold));
    Dual::new(value, -1)
}

pub fn perturbed_margin(potential: i64, threshold: i64, direction: i64) -> Dual {
    Dual::new(potential.saturating_sub(threshold), direction)
}

pub fn reward_slope(reward: i64, updates: i64) -> Dual {
    Dual::new(reward, updates)
}

#[cfg(test)]
#[path = "dual_tests.rs"]
mod tests;
