use crate::ir::MirProgram;
use crate::verify_system::{Axis, AxisFinding, AxisReport};
use bpc_parser::ast::{BinaryOp, UnaryOp};

pub const BOUNDARY_CORPUS: [u64; 16] = [
    0,
    1,
    2,
    3,
    7,
    8,
    63,
    64,
    u64::MAX,
    (-2_i64).cast_unsigned(),
    (-3_i64).cast_unsigned(),
    i64::MIN.cast_unsigned(),
    i64::MAX.cast_unsigned(),
    0x5555_5555_5555_5555,
    0xAAAA_AAAA_AAAA_AAAA,
    0x0123_4567_89AB_CDEF,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Dual {
    pub value: u64,
    pub slope: Option<u64>,
}

impl Dual {
    pub const fn constant(value: u64) -> Self {
        Self {
            value,
            slope: Some(0),
        }
    }

    pub const fn variable(value: u64) -> Self {
        Self {
            value,
            slope: Some(1),
        }
    }

    const fn opaque(value: u64) -> Self {
        Self { value, slope: None }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DualExpr {
    X,
    Y,
    Const(u64),
    Binary(BinaryOp, Box<Self>, Box<Self>),
    Unary(UnaryOp, Box<Self>),
}

impl DualExpr {
    pub fn binary(op: BinaryOp, left: Self, right: Self) -> Self {
        Self::Binary(op, Box::new(left), Box::new(right))
    }

    pub fn unary(op: UnaryOp, operand: Self) -> Self {
        Self::Unary(op, Box::new(operand))
    }

    pub fn eval(&self, x: Dual, y: Dual) -> Option<Dual> {
        match self {
            Self::X => Some(x),
            Self::Y => Some(y),
            Self::Const(value) => Some(Dual::constant(*value)),
            Self::Binary(op, left, right) => binary_dual(*op, left.eval(x, y)?, right.eval(x, y)?),
            Self::Unary(op, operand) => Some(unary_dual(*op, operand.eval(x, y)?)),
        }
    }
}

fn binary_dual(op: BinaryOp, left: Dual, right: Dual) -> Option<Dual> {
    let pair_slope = left.slope.zip(right.slope);
    match op {
        BinaryOp::Add => Some(Dual {
            value: left.value.wrapping_add(right.value),
            slope: pair_slope.map(|(a, b)| a.wrapping_add(b)),
        }),
        BinaryOp::Subtract => Some(Dual {
            value: left.value.wrapping_sub(right.value),
            slope: pair_slope.map(|(a, b)| a.wrapping_sub(b)),
        }),
        BinaryOp::Multiply => Some(Dual {
            value: left.value.wrapping_mul(right.value),
            slope: pair_slope.map(|(a, b)| {
                a.wrapping_mul(right.value)
                    .wrapping_add(left.value.wrapping_mul(b))
            }),
        }),
        BinaryOp::Divide => {
            let divisor = right.value.cast_signed();
            if divisor == 0 {
                return None;
            }
            Some(Dual::opaque(
                left.value
                    .cast_signed()
                    .wrapping_div(divisor)
                    .cast_unsigned(),
            ))
        }
        BinaryOp::Remainder => {
            let divisor = right.value.cast_signed();
            if divisor == 0 {
                return None;
            }
            Some(Dual::opaque(
                left.value
                    .cast_signed()
                    .wrapping_rem(divisor)
                    .cast_unsigned(),
            ))
        }
        BinaryOp::BitAnd => Some(bitwise_and(left, right)),
        BinaryOp::BitOr => Some(bitwise_or(left, right)),
        BinaryOp::BitXor => Some(bitwise_xor(left, right)),
        BinaryOp::ShiftLeft => Some(shift_left(left, right)),
        BinaryOp::ShiftRight => Some(shift_right(left, right)),
        BinaryOp::Equal
        | BinaryOp::NotEqual
        | BinaryOp::Less
        | BinaryOp::LessEqual
        | BinaryOp::Greater
        | BinaryOp::GreaterEqual
        | BinaryOp::LogicalAnd
        | BinaryOp::LogicalOr => Some(Dual::opaque(compare_value(op, left.value, right.value))),
    }
}

fn bitwise_and(left: Dual, right: Dual) -> Dual {
    let value = left.value & right.value;
    let slope = match (left.slope, right.slope) {
        (Some(a), Some(0)) if right.value == u64::MAX => Some(a),
        (Some(_), Some(0)) if right.value == 0 => Some(0),
        (Some(0), Some(b)) if left.value == u64::MAX => Some(b),
        (Some(0), Some(_)) if left.value == 0 => Some(0),
        _ => None,
    };
    Dual { value, slope }
}

fn bitwise_or(left: Dual, right: Dual) -> Dual {
    let value = left.value | right.value;
    let slope = match (left.slope, right.slope) {
        (Some(a), Some(0)) if right.value == 0 => Some(a),
        (Some(0), Some(b)) if left.value == 0 => Some(b),
        _ => None,
    };
    Dual { value, slope }
}

fn bitwise_xor(left: Dual, right: Dual) -> Dual {
    let value = left.value ^ right.value;
    let slope = match (left.slope, right.slope) {
        (Some(a), Some(0)) if right.value == 0 => Some(a),
        (Some(0), Some(b)) if left.value == 0 => Some(b),
        _ => None,
    };
    Dual { value, slope }
}

fn shift_left(left: Dual, right: Dual) -> Dual {
    let amount = (right.value & 63) as u32;
    let value = left.value.wrapping_shl(amount);
    let slope = if right.slope == Some(0) {
        left.slope.map(|derivative| derivative.wrapping_shl(amount))
    } else {
        None
    };
    Dual { value, slope }
}

fn shift_right(left: Dual, right: Dual) -> Dual {
    let amount = (right.value & 63) as u32;
    let value = left
        .value
        .cast_signed()
        .wrapping_shr(amount)
        .cast_unsigned();
    let slope = if right.slope == Some(0) {
        left.slope.map(|derivative| {
            derivative
                .cast_signed()
                .wrapping_shr(amount)
                .cast_unsigned()
        })
    } else {
        None
    };
    Dual { value, slope }
}

fn compare_value(op: BinaryOp, left: u64, right: u64) -> u64 {
    let signed_left = left.cast_signed();
    let signed_right = right.cast_signed();
    let result = match op {
        BinaryOp::Equal => left == right,
        BinaryOp::NotEqual => left != right,
        BinaryOp::Less => signed_left < signed_right,
        BinaryOp::LessEqual => signed_left <= signed_right,
        BinaryOp::Greater => signed_left > signed_right,
        BinaryOp::GreaterEqual => signed_left >= signed_right,
        BinaryOp::LogicalAnd => left != 0 && right != 0,
        BinaryOp::LogicalOr => left != 0 || right != 0,
        _ => false,
    };
    u64::from(result)
}

fn unary_dual(op: UnaryOp, operand: Dual) -> Dual {
    match op {
        UnaryOp::Negate => Dual {
            value: operand.value.wrapping_neg(),
            slope: operand.slope.map(u64::wrapping_neg),
        },
        UnaryOp::Not => Dual::opaque(u64::from(operand.value == 0)),
        UnaryOp::BitNot => Dual::opaque(!operand.value),
        UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => operand,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DualRule {
    pub name: &'static str,
    pub left: DualExpr,
    pub right: DualExpr,
}

pub fn verify_program(_program: &MirProgram) -> AxisReport {
    verify_rules(&crate::verify_dual_rules::catalogue())
}

pub fn verify_rules(rules: &[DualRule]) -> AxisReport {
    let mut report = AxisReport::new(
        Axis::Dual,
        0,
        "dual-number rule validation on boundary corpus",
    );
    for rule in rules {
        report.checked = report.checked.saturating_add(1);
        if let Some(detail) = first_mismatch(rule) {
            report.push(AxisFinding::new(
                "V4-RULE-MISMATCH",
                rule.name,
                None,
                detail,
            ));
        }
    }
    report
}

fn first_mismatch(rule: &DualRule) -> Option<String> {
    for &x in &BOUNDARY_CORPUS {
        for &y in &BOUNDARY_CORPUS {
            for y_is_variable in [false, true] {
                let env_x = if y_is_variable {
                    Dual::constant(x)
                } else {
                    Dual::variable(x)
                };
                let env_y = if y_is_variable {
                    Dual::variable(y)
                } else {
                    Dual::constant(y)
                };
                if let Some(detail) = compare_env(rule, env_x, env_y, x, y) {
                    return Some(detail);
                }
            }
        }
    }
    None
}

fn compare_env(rule: &DualRule, x: Dual, y: Dual, x_bits: u64, y_bits: u64) -> Option<String> {
    let (Some(left), Some(right)) = (rule.left.eval(x, y), rule.right.eval(x, y)) else {
        return Some("rule evaluation is undefined on the boundary corpus".to_owned());
    };
    if left.value != right.value {
        return Some(format!(
            "x={x_bits:#x} y={y_bits:#x}: value {:#x} != {:#x}",
            left.value, right.value
        ));
    }
    if let (Some(left_slope), Some(right_slope)) = (left.slope, right.slope)
        && left_slope != right_slope
    {
        return Some(format!(
            "x={x_bits:#x} y={y_bits:#x}: slope {left_slope:#x} != {right_slope:#x}"
        ));
    }
    None
}
