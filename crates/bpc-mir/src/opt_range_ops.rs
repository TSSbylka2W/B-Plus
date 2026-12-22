use crate::opt_range::{MAX_VALUE, MIN_VALUE, Range};
use bpc_parser::ast::{BinaryOp, UnaryOp};

pub fn binary_range(op: BinaryOp, left: Range, right: Range) -> Range {
    match op {
        BinaryOp::Add => pair(left.lo.checked_add(right.lo), left.hi.checked_add(right.hi)),
        BinaryOp::Subtract => pair(left.lo.checked_sub(right.hi), left.hi.checked_sub(right.lo)),
        BinaryOp::Multiply => multiply_range(left, right),
        BinaryOp::Divide => divide_range(left, right),
        BinaryOp::Remainder => remainder_range(left, right),
        BinaryOp::BitAnd => bit_and_range(left, right),
        BinaryOp::BitOr | BinaryOp::BitXor => bit_union_range(left, right),
        BinaryOp::ShiftRight => shift_right_range(left, right),
        BinaryOp::ShiftLeft => shift_left_range(left, right),
        BinaryOp::Equal
        | BinaryOp::NotEqual
        | BinaryOp::Less
        | BinaryOp::LessEqual
        | BinaryOp::Greater
        | BinaryOp::GreaterEqual
        | BinaryOp::LogicalAnd
        | BinaryOp::LogicalOr => Range { lo: 0, hi: 1 },
    }
}

pub fn unary_range(op: UnaryOp, operand: Range) -> Range {
    match op {
        UnaryOp::Negate => pair(operand.hi.checked_neg(), operand.lo.checked_neg()),
        UnaryOp::Not => Range { lo: 0, hi: 1 },
        _ => Range::top(),
    }
}

fn pair(lo: Option<i64>, hi: Option<i64>) -> Range {
    match (lo, hi) {
        (Some(low), Some(high)) if low <= high => Range { lo: low, hi: high },
        _ => Range::top(),
    }
}

fn multiply_range(left: Range, right: Range) -> Range {
    checked_multiply_range(left, right).unwrap_or_else(Range::top)
}

pub fn checked_multiply_range(left: Range, right: Range) -> Option<Range> {
    let products = [
        left.lo.checked_mul(right.lo),
        left.lo.checked_mul(right.hi),
        left.hi.checked_mul(right.lo),
        left.hi.checked_mul(right.hi),
    ];
    let mut lo = MAX_VALUE;
    let mut hi = MIN_VALUE;
    for product in products {
        let value = product?;
        lo = lo.min(value);
        hi = hi.max(value);
    }
    Some(Range { lo, hi })
}

fn divide_range(left: Range, right: Range) -> Range {
    if right.lo == right.hi && right.lo > 0 {
        return Range {
            lo: left.lo / right.lo,
            hi: left.hi / right.lo,
        };
    }
    Range::top()
}

fn shift_count(right: Range) -> Option<u32> {
    (right.lo == right.hi).then(|| u32::try_from(right.lo.cast_unsigned() & 63).unwrap_or(0))
}

fn shift_right_range(left: Range, right: Range) -> Range {
    let Some(count) = shift_count(right) else {
        return Range::top();
    };
    Range {
        lo: left.lo >> count,
        hi: left.hi >> count,
    }
}

fn shift_left_range(left: Range, right: Range) -> Range {
    let Some(count) = shift_count(right) else {
        return Range::top();
    };
    let Some(factor) = 1_i64.checked_shl(count) else {
        return if left.lo == 0 && left.hi == 0 {
            Range::constant(0)
        } else {
            Range::top()
        };
    };
    pair(left.lo.checked_mul(factor), left.hi.checked_mul(factor))
}

fn remainder_range(left: Range, right: Range) -> Range {
    if right.lo == right.hi && right.lo > 0 && left.lo >= 0 {
        return Range {
            lo: 0,
            hi: left.hi.min(right.lo - 1),
        };
    }
    if right.lo == right.hi && right.lo > 0 && left.hi <= 0 {
        return Range {
            lo: left.lo.max(-(right.lo - 1)),
            hi: 0,
        };
    }
    Range::top()
}

fn bit_and_range(left: Range, right: Range) -> Range {
    if left.lo == left.hi && left.lo >= 0 {
        return masked_range(left.lo, right);
    }
    if right.lo == right.hi && right.lo >= 0 {
        return masked_range(right.lo, left);
    }
    if left.lo >= 0 && right.lo >= 0 {
        return Range {
            lo: 0,
            hi: left.hi.min(right.hi),
        };
    }
    Range::top()
}

fn masked_range(mask: i64, other: Range) -> Range {
    let hi = if other.lo >= 0 {
        other.hi.min(mask)
    } else {
        mask
    };
    Range { lo: 0, hi }
}

fn bit_union_range(left: Range, right: Range) -> Range {
    if left.lo < 0 || right.lo < 0 {
        return Range::top();
    }
    let hi = left.hi.max(right.hi);
    let Some(bound) = hi
        .cast_unsigned()
        .checked_add(1)
        .and_then(u64::checked_next_power_of_two)
    else {
        return Range {
            lo: 0,
            hi: MAX_VALUE,
        };
    };
    Range {
        lo: 0,
        hi: (bound - 1).cast_signed(),
    }
}
