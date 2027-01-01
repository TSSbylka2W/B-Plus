use crate::emit::Emitter;
use bpc_mir::{MirVReg, Range};

pub fn division_checks_required(left: Range, right: Range) -> bool {
    let right_nonzero = right.lo > 0 || right.hi < 0;
    if !right_nonzero {
        return true;
    }
    let right_has_neg_one = right.lo <= -1 && right.hi >= -1;
    let left_has_min = left.lo == i64::MIN;
    right_has_neg_one && left_has_min
}

pub fn bounds_check_required(index: Range, length: Range) -> bool {
    index.lo < 0 || index.hi >= length.lo
}

impl Emitter<'_> {
    pub(super) fn range_of(&self, reg: MirVReg) -> Range {
        self.ranges
            .get(reg.index())
            .copied()
            .unwrap_or_else(Range::top)
    }
}

#[cfg(test)]
mod tests {
    use super::{bounds_check_required, division_checks_required};
    use bpc_mir::Range;

    #[test]
    fn proves_nonzero_division_safe() {
        let left = Range { lo: -100, hi: 100 };
        let right = Range { lo: 1, hi: 8 };
        assert!(!division_checks_required(left, right));
        let negative = Range { lo: -8, hi: -1 };
        assert!(!division_checks_required(left, negative));
        let min_left = Range {
            lo: i64::MIN,
            hi: i64::MAX,
        };
        assert!(division_checks_required(min_left, negative));
        let maybe_zero = Range { lo: 0, hi: 8 };
        assert!(division_checks_required(left, maybe_zero));
    }

    #[test]
    fn proves_span_bounds_safe() {
        let index = Range { lo: 0, hi: 7 };
        let length = Range { lo: 8, hi: 8 };
        assert!(!bounds_check_required(index, length));
        let negative = Range { lo: -1, hi: 7 };
        assert!(bounds_check_required(negative, length));
        let short = Range { lo: 0, hi: 7 };
        assert!(bounds_check_required(index, short));
    }
}
