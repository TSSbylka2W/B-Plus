use bpc_parser::ast::BinaryOp;

pub(crate) const LIM: i128 = 1 << 60;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Range {
    pub lo: i128,
    pub hi: i128,
}

impl Range {
    pub const fn new(lo: i128, hi: i128) -> Self {
        Self { lo, hi }
    }

    pub const fn unknown() -> Self {
        Self {
            lo: -LIM,
            hi: LIM,
        }
    }

    pub const fn exact(value: i128) -> Self {
        Self {
            lo: value,
            hi: value,
        }
    }

    pub const fn is_finite(self) -> bool {
        self.lo > -LIM / 2 && self.hi < LIM / 2
    }

    pub fn hull(self, other: Self) -> Self {
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }

    pub fn intersect(self, other: Self) -> Option<Self> {
        let lo = self.lo.max(other.lo);
        let hi = self.hi.min(other.hi);
        (lo <= hi).then_some(Self { lo, hi })
    }

    pub fn clamp(self) -> Self {
        Self {
            lo: self.lo.clamp(-LIM, LIM),
            hi: self.hi.clamp(-LIM, LIM),
        }
    }

    pub fn add(self, other: Self) -> Self {
        Self {
            lo: self.lo.saturating_add(other.lo),
            hi: self.hi.saturating_add(other.hi),
        }
        .clamp()
    }

    pub fn sub(self, other: Self) -> Self {
        Self {
            lo: self.lo.saturating_sub(other.hi),
            hi: self.hi.saturating_sub(other.lo),
        }
        .clamp()
    }

    pub fn mul(self, other: Self) -> Self {
        let products = [
            self.lo.saturating_mul(other.lo),
            self.lo.saturating_mul(other.hi),
            self.hi.saturating_mul(other.lo),
            self.hi.saturating_mul(other.hi),
        ];
        let lo = products.iter().copied().min().unwrap_or(-LIM);
        let hi = products.iter().copied().max().unwrap_or(LIM);
        Self { lo, hi }.clamp()
    }

    pub fn div(self, other: Self, signed: bool) -> Option<Self> {
        if other.lo <= 0 && other.hi >= 0 {
            return None;
        }
        if !signed && (self.lo < 0 || other.lo < 0) {
            return Some(Self::unknown());
        }
        let pairs = [
            (self.lo, other.lo),
            (self.lo, other.hi),
            (self.hi, other.lo),
            (self.hi, other.hi),
        ];
        let mut lo = LIM;
        let mut hi = -LIM;
        for (a, b) in pairs {
            let value = a / b;
            lo = lo.min(value);
            hi = hi.max(value);
        }
        Some(Self { lo, hi }.clamp())
    }
}

pub(crate) fn arithmetic(op: BinaryOp, left: Range, right: Range, signed: bool) -> Option<Range> {
    let range = match op {
        BinaryOp::Add => left.add(right),
        BinaryOp::Subtract => left.sub(right),
        BinaryOp::Multiply => left.mul(right),
        BinaryOp::Divide => left.div(right, signed)?,
        BinaryOp::Remainder => {
            if right.lo <= 0 && right.hi >= 0 {
                return None;
            }
            let bound = left
                .lo
                .abs()
                .max(left.hi.abs())
                .min(right.lo.abs().max(right.hi.abs()).saturating_sub(1));
            Range::new(-bound, bound)
        }
        BinaryOp::BitAnd => {
            if left.lo >= 0 && right.lo >= 0 {
                Range::new(0, left.hi.min(right.hi).max(0))
            } else {
                Range::unknown()
            }
        }
        BinaryOp::BitOr | BinaryOp::BitXor => {
            if left.lo >= 0 && right.lo >= 0 {
                Range::new(0, LIM)
            } else {
                Range::unknown()
            }
        }
        BinaryOp::ShiftLeft => {
            if left.lo >= 0 && right.lo >= 0 && right.hi < 63 {
                let shift = right.hi.max(0);
                Range::new(
                    left.lo.saturating_mul(1_i128 << u32::try_from(shift.min(100)).unwrap_or(100)),
                    left.hi.saturating_mul(1_i128 << u32::try_from(shift.min(100)).unwrap_or(100)),
                )
                .clamp()
            } else {
                Range::unknown()
            }
        }
        BinaryOp::ShiftRight => {
            if left.lo >= 0 && right.lo >= 0 {
                Range::new(left.lo >> right.lo.clamp(0, 126) as u32, left.hi)
            } else {
                Range::unknown()
            }
        }
        _ => return None,
    };
    Some(range)
}

