use super::domain::{Bound, Interval};
use bpc_parser::ast::BinaryOp;
pub(super) fn integer_sqrt(value: i128) -> i128 {
    if value <= 0 {
        return 0;
    }
    let mut x = value;
    let mut y = x.midpoint(1);
    while y < x {
        x = y;
        y = x.midpoint(value / x);
    }
    x
}

pub(super) fn constant_of(interval: &Interval) -> Option<i128> {
    match (&interval.lo, &interval.hi) {
        (Bound::Const(lo), Bound::Const(hi)) if lo == hi => Some(*lo),
        _ => None,
    }
}

pub(super) fn constant_hi(interval: &Interval) -> Option<i128> {
    match interval.hi {
        Bound::Const(value) => Some(value),
        _ => None,
    }
}

pub(super) fn is_comparison(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
    )
}

pub(super) fn eval_int_compare(op: BinaryOp, left: i128, right: i128) -> bool {
    match op {
        BinaryOp::Equal => left == right,
        BinaryOp::NotEqual => left != right,
        BinaryOp::Less => left < right,
        BinaryOp::LessEqual => left <= right,
        BinaryOp::Greater => left > right,
        BinaryOp::GreaterEqual => left >= right,
        _ => false,
    }
}

pub(super) fn negate_op(op: BinaryOp) -> BinaryOp {
    match op {
        BinaryOp::Equal => BinaryOp::NotEqual,
        BinaryOp::NotEqual => BinaryOp::Equal,
        BinaryOp::Less => BinaryOp::GreaterEqual,
        BinaryOp::LessEqual => BinaryOp::Greater,
        BinaryOp::Greater => BinaryOp::LessEqual,
        BinaryOp::GreaterEqual => BinaryOp::Less,
        other => other,
    }
}

pub(super) fn flip_op(op: BinaryOp) -> BinaryOp {
    match op {
        BinaryOp::Less => BinaryOp::Greater,
        BinaryOp::LessEqual => BinaryOp::GreaterEqual,
        BinaryOp::Greater => BinaryOp::Less,
        BinaryOp::GreaterEqual => BinaryOp::LessEqual,
        other => other,
    }
}
