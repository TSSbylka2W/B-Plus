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

fn int_to_f64(value: i128) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(if value < 0 {
        f64::NEG_INFINITY
    } else {
        f64::INFINITY
    })
}

fn f64_to_i128_trunc(value: f64) -> Option<i128> {
    if value == 0.0 {
        return Some(0);
    }
    format!("{:.0}", value.trunc()).parse::<i128>().ok()
}

fn fits_float(value: f64, max: i128) -> bool {
    f64_to_i128_trunc(value).is_none_or(|back| back <= max)
}

fn above_float(value: f64, min: i128) -> bool {
    f64_to_i128_trunc(value).is_none_or(|back| back >= min)
}

fn lower_float(mut value: f64, max: i128) -> f64 {
    while !fits_float(value, max) {
        value = value.next_down();
    }
    value
}

fn upper_float(mut value: f64, min: i128) -> f64 {
    while !above_float(value, min) {
        value = value.next_up();
    }
    value
}

pub fn cast_to_int(interval: &FloatInterval, kind: IntKind) -> (Option<Interval>, bool, bool) {
    let (min, max) = int_range(kind);
    let definitely_bad = interval.definitely_nonfinite();
    let mut may_bad = interval.may_be_nonfinite();
    if !interval.has_numeric() {
        return (None, definitely_bad, true);
    }
    let max_f = lower_float(int_to_f64(max), max);
    let min_f = upper_float(int_to_f64(min), min);
    let outside = interval.lo > max_f || interval.hi < min_f;
    let definitely_bad = definitely_bad || outside;
    may_bad |= outside || interval.lo < min_f || interval.hi > max_f;
    if interval.lo.is_finite()
        && interval.hi.is_finite()
        && interval.lo >= min_f
        && interval.hi <= max_f
    {
        let lo = f64_to_i128_trunc(interval.lo)
            .unwrap_or(min)
            .clamp(min, max);
        let hi = f64_to_i128_trunc(interval.hi)
            .unwrap_or(max)
            .clamp(min, max);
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
