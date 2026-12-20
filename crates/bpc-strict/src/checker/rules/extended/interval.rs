use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal, UnaryOp};
use domain::{Interval, add_interval, div_interval, mul_interval, rem_interval, sub_interval};
use std::collections::BTreeMap;
mod domain {
    pub use super::super::super::domain::*;
}

pub type Env = BTreeMap<String, Interval>;

pub fn eval_expr(expr: &Expr, env: &Env) -> Option<Interval> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => text.parse::<i128>().ok().map(Interval::constant),
        ExprKind::Identifier(name) => env.get(name).cloned(),
        ExprKind::Paren(inner) => eval_expr(inner, env),
        ExprKind::Unary { op, operand } => {
            let value = eval_expr(operand, env)?;
            match op {
                UnaryOp::Negate => sub_interval(&Interval::constant(0), &value),
                _ => None,
            }
        }
        ExprKind::Binary { op, left, right } => {
            let left = eval_expr(left, env)?;
            let right = eval_expr(right, env)?;
            match op {
                BinaryOp::Add => add_interval(&left, &right),
                BinaryOp::Subtract => sub_interval(&left, &right),
                BinaryOp::Multiply => mul_interval(&left, &right),
                BinaryOp::Divide => div_interval(&left, &right),
                BinaryOp::Remainder => rem_interval(&left, &right),
                BinaryOp::BitAnd
                | BinaryOp::BitOr
                | BinaryOp::BitXor
                | BinaryOp::ShiftLeft
                | BinaryOp::ShiftRight => {
                    super::super::bit_interval::eval_bitwise(*op, &left, &right)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

pub fn eval_bool(expr: &Expr, env: &Env) -> Option<bool> {
    match &expr.kind {
        ExprKind::Literal(Literal::Bool(value)) => Some(*value),
        ExprKind::Paren(inner) => eval_bool(inner, env),
        ExprKind::Unary {
            op: UnaryOp::Not,
            operand,
        } => eval_bool(operand, env).map(|value| !value),
        ExprKind::Binary { op, left, right } => match op {
            BinaryOp::LogicalAnd => match (eval_bool(left, env), eval_bool(right, env)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            BinaryOp::LogicalOr => match (eval_bool(left, env), eval_bool(right, env)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            _ => compare(*op, &eval_expr(left, env)?, &eval_expr(right, env)?),
        },
        _ => None,
    }
}

pub fn compare(op: BinaryOp, left: &Interval, right: &Interval) -> Option<bool> {
    let le = matches!(
        domain::bound_cmp(&left.hi, &right.lo),
        Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
    );
    let ge = matches!(
        domain::bound_cmp(&left.lo, &right.hi),
        Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
    );
    let lt = matches!(
        domain::bound_cmp(&left.hi, &right.lo),
        Some(std::cmp::Ordering::Less)
    );
    let gt = matches!(
        domain::bound_cmp(&left.lo, &right.hi),
        Some(std::cmp::Ordering::Greater)
    );
    let disjoint = matches!(
        domain::bound_cmp(&left.hi, &right.lo),
        Some(std::cmp::Ordering::Less)
    ) || matches!(
        domain::bound_cmp(&left.lo, &right.hi),
        Some(std::cmp::Ordering::Greater)
    );
    match op {
        BinaryOp::Less => {
            if lt {
                Some(true)
            } else if ge {
                Some(false)
            } else {
                None
            }
        }
        BinaryOp::LessEqual => {
            if le {
                Some(true)
            } else if gt {
                Some(false)
            } else {
                None
            }
        }
        BinaryOp::Greater => {
            if gt {
                Some(true)
            } else if le {
                Some(false)
            } else {
                None
            }
        }
        BinaryOp::GreaterEqual => {
            if ge {
                Some(true)
            } else if lt {
                Some(false)
            } else {
                None
            }
        }
        BinaryOp::Equal => {
            if left == right {
                Some(true)
            } else if disjoint {
                Some(false)
            } else {
                None
            }
        }
        BinaryOp::NotEqual => {
            if disjoint {
                Some(true)
            } else if left == right {
                Some(false)
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn interval_of_type(ty: &bpc_parser::ast::TypeExpr) -> Option<Interval> {
    match ty {
        bpc_parser::ast::TypeExpr::Range { lo, hi, .. } => {
            let (Some(lo), Some(hi)) = (lo.as_const(), hi.as_const()) else {
                return None;
            };
            Some(Interval {
                lo: domain::Bound::Const(lo),
                hi: domain::Bound::Const(hi.saturating_sub(1)),
            })
        }
        bpc_parser::ast::TypeExpr::Named(name) => bpc_typecheck::IntKind::from_name(name)
            .map(|kind| Interval::from_type(&bpc_typecheck::Ty::Int(kind))),
        _ => None,
    }
}
