use crate::ast::{render_expr, strip};
use crate::egraph::optimize_expr;
use crate::egraph_node::Algebra;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal, UnaryOp};
use std::collections::BTreeMap;

const MIN: i128 = i64::MIN as i128;
const MAX: i128 = i64::MAX as i128;

#[derive(Clone, Copy, Debug)]
pub struct Interval {
    pub lo: i128,
    pub hi: i128,
}

impl Interval {
    pub fn full() -> Self {
        Self { lo: MIN, hi: MAX }
    }

    fn bounded(lo: i128, hi: i128) -> Self {
        let lo = lo.clamp(MIN, MAX);
        let hi = hi.clamp(MIN, MAX);
        if lo > hi {
            Self::full()
        } else {
            Self { lo, hi }
        }
    }
}

pub fn key(expr: &Expr) -> String {
    let normalized =
        optimize_expr(expr, Algebra::Ring).map_or_else(|| expr.clone(), |(optimized, _)| optimized);
    render_expr(&normalized)
}

pub fn predicate(expr: &Expr, env: &BTreeMap<String, Interval>, assumed: &[Expr]) -> bool {
    let expr = strip(expr);
    if assumed.iter().any(|fact| key(fact) == key(expr)) {
        return true;
    }
    match &expr.kind {
        ExprKind::Literal(Literal::Bool(value)) => *value,
        ExprKind::Unary {
            op: UnaryOp::Not,
            operand,
        } => !predicate(operand, env, assumed),
        ExprKind::Binary {
            op: BinaryOp::LogicalAnd,
            left,
            right,
        } => predicate(left, env, assumed) && predicate(right, env, assumed),
        ExprKind::Binary {
            op: BinaryOp::LogicalOr,
            left,
            right,
        } => predicate(left, env, assumed) || predicate(right, env, assumed),
        ExprKind::Binary { op, left, right } => {
            let (Some(l), Some(r)) = (interval_of(left, env), interval_of(right, env)) else {
                return false;
            };
            let same = key(left) == key(right);
            match op {
                BinaryOp::Equal => same || (l.lo == l.hi && r.lo == r.hi && l.lo == r.lo),
                BinaryOp::NotEqual => {
                    l.hi < r.lo || r.hi < l.lo || (l.lo == l.hi && r.lo == r.hi && l.lo != r.lo)
                }
                BinaryOp::Less => l.hi < r.lo,
                BinaryOp::LessEqual => same || l.hi <= r.lo,
                BinaryOp::Greater => l.lo > r.hi,
                BinaryOp::GreaterEqual => same || l.lo >= r.hi,
                _ => false,
            }
        }
        _ => false,
    }
}

fn interval_of(expr: &Expr, env: &BTreeMap<String, Interval>) -> Option<Interval> {
    let expr = strip(expr);
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            let value = text.parse::<i128>().ok()?;
            Some(Interval::bounded(value, value))
        }
        ExprKind::Identifier(name) => Some(env.get(name).copied().unwrap_or_else(Interval::full)),
        ExprKind::Paren(inner) => interval_of(inner, env),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => {
            let inner = interval_of(operand, env)?;
            Some(Interval::bounded(-inner.hi, -inner.lo))
        }
        ExprKind::Binary { op, left, right } => {
            let l = interval_of(left, env)?;
            let r = interval_of(right, env)?;
            let (lo, hi) = match op {
                BinaryOp::Add => (l.lo.saturating_add(r.lo), l.hi.saturating_add(r.hi)),
                BinaryOp::Subtract => (l.lo.saturating_sub(r.hi), l.hi.saturating_sub(r.lo)),
                BinaryOp::Multiply => {
                    let values = [
                        l.lo.saturating_mul(r.lo),
                        l.lo.saturating_mul(r.hi),
                        l.hi.saturating_mul(r.lo),
                        l.hi.saturating_mul(r.hi),
                    ];
                    let lo = values.iter().copied().min().unwrap_or(MIN);
                    let hi = values.iter().copied().max().unwrap_or(MAX);
                    (lo, hi)
                }
                BinaryOp::ShiftLeft if r.lo == r.hi && (0..32).contains(&r.lo) => {
                    let factor = 1_i128 << r.lo;
                    (l.lo.saturating_mul(factor), l.hi.saturating_mul(factor))
                }
                BinaryOp::ShiftRight if r.lo == r.hi && (0..32).contains(&r.lo) => {
                    (l.lo >> r.lo, l.hi >> r.lo)
                }
                _ => return None,
            };
            Some(Interval::bounded(lo, hi))
        }
        ExprKind::Call { callee, args } if args.len() == 2 => {
            let ExprKind::Identifier(name) = &strip(callee).kind else {
                return None;
            };
            let l = interval_of(&args[0], env)?;
            let r = interval_of(&args[1], env)?;
            match name.as_str() {
                "max_i64" => Some(Interval {
                    lo: l.lo.max(r.lo),
                    hi: l.hi.max(r.hi),
                }),
                "min_i64" => Some(Interval {
                    lo: l.lo.min(r.lo),
                    hi: l.hi.min(r.hi),
                }),
                _ => None,
            }
        }
        _ => None,
    }
}

fn as_const(expr: &Expr) -> Option<i128> {
    match &strip(expr).kind {
        ExprKind::Literal(Literal::Int(text)) => text.parse::<i128>().ok(),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => as_const(operand).map(|value| -value),
        _ => None,
    }
}

fn flip(op: BinaryOp) -> BinaryOp {
    match op {
        BinaryOp::Less => BinaryOp::Greater,
        BinaryOp::LessEqual => BinaryOp::GreaterEqual,
        BinaryOp::Greater => BinaryOp::Less,
        BinaryOp::GreaterEqual => BinaryOp::LessEqual,
        other => other,
    }
}

pub fn apply_requirement(expr: &Expr, env: &mut BTreeMap<String, Interval>) {
    let expr = strip(expr);
    if let ExprKind::Binary {
        op: BinaryOp::LogicalAnd,
        left,
        right,
    } = &expr.kind
    {
        apply_requirement(left, env);
        apply_requirement(right, env);
        return;
    }
    let ExprKind::Binary { op, left, right } = &expr.kind else {
        return;
    };
    let (name, value, op) = if let (ExprKind::Identifier(name), Some(value)) =
        (&strip(left).kind, as_const(right))
    {
        (name.clone(), value, *op)
    } else if let (Some(value), ExprKind::Identifier(name)) = (as_const(left), &strip(right).kind) {
        (name.clone(), value, flip(*op))
    } else {
        return;
    };
    let entry = env.entry(name).or_insert_with(Interval::full);
    match op {
        BinaryOp::GreaterEqual => entry.lo = entry.lo.max(value),
        BinaryOp::Greater => entry.lo = entry.lo.max(value.saturating_add(1)),
        BinaryOp::LessEqual => entry.hi = entry.hi.min(value),
        BinaryOp::Less => entry.hi = entry.hi.min(value.saturating_sub(1)),
        BinaryOp::Equal => {
            entry.lo = entry.lo.max(value);
            entry.hi = entry.hi.min(value);
        }
        _ => {}
    }
}
