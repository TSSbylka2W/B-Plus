use crate::ty::IntKind;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal, UnaryOp};

pub fn int_range(kind: IntKind) -> (i128, i128) {
    let bits = kind.bits();
    if kind.is_signed() {
        let max = (1_i128 << (bits - 1)) - 1;
        (-max - 1, max)
    } else {
        (0, (1_i128 << bits) - 1)
    }
}

pub fn fits_int(kind: IntKind, value: i128) -> bool {
    let (low, high) = int_range(kind);
    value >= low && value <= high
}

pub fn eval_int(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => parse_int(text),
        ExprKind::Literal(Literal::Bool(value)) => Some(i128::from(*value)),
        ExprKind::Paren(inner) => eval_int(inner),
        ExprKind::Unary { op, operand } => {
            let value = eval_int(operand)?;
            match op {
                UnaryOp::Negate => value.checked_neg(),
                UnaryOp::BitNot => Some(!value),
                _ => None,
            }
        }
        ExprKind::Binary { op, left, right } => {
            let left = eval_int(left)?;
            let right = eval_int(right)?;
            eval_binary(*op, left, right)
        }
        _ => None,
    }
}

fn parse_int(text: &str) -> Option<i128> {
    let cleaned: String = text.chars().filter(|ch| *ch != '_').collect();
    let (radix, digits) = match cleaned.get(..2).map(str::to_ascii_lowercase).as_deref() {
        Some("0x") => (16_u32, cleaned.get(2..)?),
        Some("0b") => (2_u32, cleaned.get(2..)?),
        Some("0o") => (8_u32, cleaned.get(2..)?),
        _ => (10_u32, cleaned.as_str()),
    };
    let value = u128::from_str_radix(digits, radix).ok()?;
    i128::try_from(value).ok()
}

fn eval_binary(op: BinaryOp, left: i128, right: i128) -> Option<i128> {
    match op {
        BinaryOp::Add => left.checked_add(right),
        BinaryOp::Subtract => left.checked_sub(right),
        BinaryOp::Multiply => left.checked_mul(right),
        BinaryOp::Divide => {
            if right == 0 {
                None
            } else {
                left.checked_div(right)
            }
        }
        BinaryOp::Remainder => {
            if right == 0 {
                None
            } else {
                left.checked_rem(right)
            }
        }
        BinaryOp::BitAnd => Some(left & right),
        BinaryOp::BitOr => Some(left | right),
        BinaryOp::BitXor => Some(left ^ right),
        BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
            let shift = u32::try_from(right).ok()?;
            if shift >= 128 {
                return None;
            }
            if op == BinaryOp::ShiftLeft {
                left.checked_shl(shift)
            } else {
                left.checked_shr(shift)
            }
        }
        BinaryOp::Equal => Some(i128::from(left == right)),
        BinaryOp::NotEqual => Some(i128::from(left != right)),
        BinaryOp::Less => Some(i128::from(left < right)),
        BinaryOp::LessEqual => Some(i128::from(left <= right)),
        BinaryOp::Greater => Some(i128::from(left > right)),
        BinaryOp::GreaterEqual => Some(i128::from(left >= right)),
        BinaryOp::LogicalAnd => Some(i128::from(left != 0 && right != 0)),
        BinaryOp::LogicalOr => Some(i128::from(left != 0 || right != 0)),
    }
}
