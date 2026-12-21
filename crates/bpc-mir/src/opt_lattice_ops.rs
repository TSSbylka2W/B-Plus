use crate::opt_lattice::{Congruence, Fact, KnownBits};
use crate::opt_lattice_bits::{binary_bits, shift_amount, subtract_bits};
use bpc_parser::ast::{BinaryOp, UnaryOp};

pub fn binary_fact(op: BinaryOp, left: Fact, right: Fact, same: bool) -> Fact {
    if let Some(outcome) = compare_truth(op, left, right, same) {
        return Fact::constant_bits(u64::from(outcome));
    }
    let range = crate::opt_range_ops::binary_range(op, left.range, right.range);
    let bits = binary_bits(op, left, right);
    let congruence = binary_congruence(op, left, right, bits);
    Fact {
        range,
        congruence,
        bits,
    }
}

fn binary_congruence(op: BinaryOp, left: Fact, right: Fact, bits: KnownBits) -> Congruence {
    let computed = match op {
        BinaryOp::Add => left.congruence.add(right.congruence),
        BinaryOp::Subtract => left.congruence.subtract(right.congruence),
        BinaryOp::Multiply => multiply_congruence(left, right),
        BinaryOp::ShiftLeft => shift_left_congruence(left, right),
        _ => Congruence::top(),
    };
    let derived = Congruence::from_bits(bits);
    computed.meet(derived).unwrap_or(computed)
}

fn multiply_congruence(left: Fact, right: Fact) -> Congruence {
    if let Some(value) = right.exact().and_then(|bits| i64::try_from(bits).ok()) {
        return left.congruence.scale(value);
    }
    if let Some(value) = left.exact().and_then(|bits| i64::try_from(bits).ok()) {
        return right.congruence.scale(value);
    }
    left.congruence.multiply(right.congruence)
}

fn shift_left_congruence(left: Fact, right: Fact) -> Congruence {
    let Some(amount) = shift_amount(right) else {
        return Congruence::top();
    };
    if amount == 0 {
        return left.congruence;
    }
    let Ok(factor) = i64::try_from(1_u64 << amount) else {
        return left.congruence;
    };
    left.congruence.scale(factor)
}

pub fn unary_fact(op: UnaryOp, operand: Fact) -> Fact {
    match op {
        UnaryOp::Negate => {
            let range = crate::opt_range_ops::unary_range(op, operand.range);
            let bits = subtract_bits(KnownBits::constant(0), operand.bits);
            let congruence = operand.congruence.negate();
            Fact {
                range,
                congruence,
                bits,
            }
        }
        UnaryOp::Not => {
            if let Some(truth) = operand.truth() {
                return Fact::constant_bits(u64::from(!truth));
            }
            bool_fact()
        }
        UnaryOp::BitNot => Fact {
            range: crate::opt_range_ops::unary_range(op, operand.range),
            congruence: Congruence::top(),
            bits: KnownBits {
                zeros: operand.bits.ones,
                ones: operand.bits.zeros,
            },
        },
        _ => operand,
    }
}

pub fn bool_fact() -> Fact {
    Fact {
        range: crate::opt_range::Range { lo: 0, hi: 1 },
        congruence: Congruence::top(),
        bits: KnownBits {
            zeros: !1_u64,
            ones: 0,
        },
    }
}

fn compare_truth(op: BinaryOp, left: Fact, right: Fact, same: bool) -> Option<bool> {
    if same && is_pure_compare(op) {
        return match op {
            BinaryOp::Equal | BinaryOp::LessEqual | BinaryOp::GreaterEqual => Some(true),
            BinaryOp::NotEqual | BinaryOp::Less | BinaryOp::Greater => Some(false),
            _ => None,
        };
    }
    match op {
        BinaryOp::Equal => equal_truth(left, right),
        BinaryOp::NotEqual => equal_truth(left, right).map(|value| !value),
        BinaryOp::Less => order_truth(left, right, true, false),
        BinaryOp::LessEqual => order_truth(left, right, true, true),
        BinaryOp::Greater => order_truth(right, left, true, false),
        BinaryOp::GreaterEqual => order_truth(right, left, true, true),
        BinaryOp::LogicalAnd => logical_truth(left, right, false),
        BinaryOp::LogicalOr => logical_truth(left, right, true),
        _ => None,
    }
}

fn is_pure_compare(op: BinaryOp) -> bool {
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

fn equal_truth(left: Fact, right: Fact) -> Option<bool> {
    if left.bits.conflicts(right.bits) || left.congruence.contradicts(right.congruence) {
        return Some(false);
    }
    if left.range.hi < right.range.lo || right.range.hi < left.range.lo {
        return Some(false);
    }
    match (left.exact(), right.exact()) {
        (Some(a), Some(b)) => Some(a == b),
        _ => None,
    }
}

fn order_truth(left: Fact, right: Fact, strict: bool, allow_equal: bool) -> Option<bool> {
    let ordered = if strict {
        left.range.hi < right.range.lo
    } else {
        left.range.hi <= right.range.lo
    };
    if ordered {
        return Some(true);
    }
    let reversed = if allow_equal {
        left.range.lo > right.range.hi
    } else {
        left.range.lo >= right.range.hi
    };
    if reversed {
        return Some(false);
    }
    None
}

fn logical_truth(left: Fact, right: Fact, either: bool) -> Option<bool> {
    let first = left.truth();
    let second = right.truth();
    if either {
        if first == Some(true) || second == Some(true) {
            return Some(true);
        }
        if first == Some(false) && second == Some(false) {
            return Some(false);
        }
        return None;
    }
    if first == Some(false) || second == Some(false) {
        return Some(false);
    }
    if first == Some(true) && second == Some(true) {
        return Some(true);
    }
    None
}
