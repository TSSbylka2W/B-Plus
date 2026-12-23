use super::domain::{Bound, Interval, int_range};
use super::float_domain::FloatInterval;
use bpc_typecheck::IntKind;

pub fn parse_literal(text: &str) -> Option<f64> {
    let cleaned = text.replace('_', "");
    let trimmed = cleaned
        .strip_suffix("f32")
        .or_else(|| cleaned.strip_suffix("f64"))
        .unwrap_or(&cleaned);
    trimmed.parse::<f64>().ok()
}

pub fn parse_literal_f32(text: &str) -> Option<f32> {
    let cleaned = text.replace('_', "");
    let trimmed = cleaned
        .strip_suffix("f32")
        .or_else(|| cleaned.strip_suffix("f64"))
        .unwrap_or(&cleaned);
    trimmed.parse::<f32>().ok()
}

pub fn literal_is_f32(text: &str) -> bool {
    text.ends_with("f32")
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn cast_to_int(interval: &FloatInterval, kind: IntKind) -> (Option<Interval>, bool, bool) {
    let (min, max) = int_range(kind);
    let definitely_bad = interval.definitely_nonfinite();
    let mut may_bad = interval.may_be_nonfinite();
    if !interval.has_numeric() {
        return (None, definitely_bad, true);
    }
    let mut max_f = max as f64;
    while (max_f as i128) > max {
        max_f = max_f.next_down();
    }
    let mut min_f = min as f64;
    while (min_f as i128) < min {
        min_f = min_f.next_up();
    }
    let outside = interval.lo > max_f || interval.hi < min_f;
    let definitely_bad = definitely_bad || outside;
    may_bad |= outside || interval.lo < min_f || interval.hi > max_f;
    if interval.lo.is_finite()
        && interval.hi.is_finite()
        && interval.lo >= min_f
        && interval.hi <= max_f
    {
        let lo = (interval.lo.trunc() as i128).clamp(min, max);
        let hi = (interval.hi.trunc() as i128).clamp(min, max);
        return (
            Some(Interval {
                lo: Bound::Const(lo),
                hi: Bound::Const(hi),
            }),
            definitely_bad,
            may_bad,
        );
    }
    (None, definitely_bad, may_bad)
}
