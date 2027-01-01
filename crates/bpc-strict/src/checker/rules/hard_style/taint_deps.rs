use super::taint_params::block_deps;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal, UnaryOp};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Deps = BTreeSet<String>;
pub(super) type Taint = BTreeMap<String, Deps>;

fn literal_int(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            crate::literal::parse_integer(text).and_then(|value| i128::try_from(value).ok())
        }
        ExprKind::Paren(inner) => literal_int(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => literal_int(operand).and_then(i128::checked_neg),
        _ => None,
    }
}

fn is_int(expr: &Expr, value: i128) -> bool {
    literal_int(expr) == Some(value)
}

fn same_identifier(left: &Expr, right: &Expr) -> bool {
    matches!(
        (&left.kind, &right.kind),
        (ExprKind::Identifier(a), ExprKind::Identifier(b)) if a == b
    )
}

pub(super) fn add_deps(target: &mut Deps, source: &Deps) {
    for name in source {
        target.insert(name.clone());
    }
}

pub(super) fn deps(expr: &Expr, taint: &Taint) -> Deps {
    match &expr.kind {
        ExprKind::Literal(_)
        | ExprKind::Return(None)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Sizeof(_)
        | ExprKind::Alignof(_) => Deps::new(),
        ExprKind::Identifier(name) => taint.get(name).cloned().unwrap_or_default(),
        ExprKind::Binary { op, left, right } => binary_deps(*op, left, right, taint),
        ExprKind::Unary { operand, .. } => deps(operand, taint),
        ExprKind::Call { callee, args } => {
            let mut out = deps(callee, taint);
            for arg in args {
                add_deps(&mut out, &deps(arg, taint));
            }
            out
        }
        ExprKind::Member { object, .. } => deps(object, taint),
        ExprKind::Index { object, index } => {
            let mut out = deps(object, taint);
            add_deps(&mut out, &deps(index, taint));
            out
        }
        ExprKind::Array(elements) => {
            let mut out = Deps::new();
            for element in elements {
                add_deps(&mut out, &deps(element, taint));
            }
            out
        }
        ExprKind::ArrayRepeat { element, .. } => deps(element, taint),
        ExprKind::StructLiteral { fields, .. } => {
            let mut out = Deps::new();
            for field in fields {
                add_deps(&mut out, &deps(&field.value, taint));
            }
            out
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            let mut out = deps(condition, taint);
            add_deps(&mut out, &block_deps(then_branch, taint));
            if let Some(branch) = else_branch {
                add_deps(&mut out, &deps(branch, taint));
            }
            out
        }
        ExprKind::Match { scrutinee, arms } => {
            let mut out = deps(scrutinee, taint);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    add_deps(&mut out, &deps(guard, taint));
                }
                add_deps(&mut out, &deps(&arm.body, taint));
            }
            out
        }
        ExprKind::Block(block) => block_deps(block, taint),
        ExprKind::Range { start, end, .. } => {
            let mut out = Deps::new();
            if let Some(start) = start {
                add_deps(&mut out, &deps(start, taint));
            }
            if let Some(end) = end {
                add_deps(&mut out, &deps(end, taint));
            }
            out
        }
        ExprKind::Assign { target, value, .. } => {
            let mut out = deps(value, taint);
            add_deps(&mut out, &deps(target, taint));
            out
        }
        ExprKind::Return(Some(value)) => deps(value, taint),
        ExprKind::Try(inner) | ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => {
            deps(inner, taint)
        }
    }
}

fn binary_deps(op: BinaryOp, left: &Expr, right: &Expr, taint: &Taint) -> Deps {
    match op {
        BinaryOp::Multiply
            if is_int(left, 0) || is_int(right, 0) || is_int(left, 1) || is_int(right, 1) =>
        {
            return Deps::new();
        }
        BinaryOp::Add | BinaryOp::BitXor
            if same_identifier(left, right) || is_int(left, 0) || is_int(right, 0) =>
        {
            return Deps::new();
        }
        BinaryOp::Subtract if same_identifier(left, right) || is_int(right, 0) => {
            return Deps::new();
        }
        BinaryOp::BitAnd if is_int(left, 0) || is_int(right, 0) => return Deps::new(),
        _ => {}
    }
    let mut out = deps(left, taint);
    add_deps(&mut out, &deps(right, taint));
    out
}
