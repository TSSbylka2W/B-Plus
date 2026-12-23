use crate::ast::{binary, call, unary};
use bpc_parser::ast::{Expr, ExprKind};
use std::collections::BTreeMap;

pub fn substitute(expr: &Expr, bindings: &BTreeMap<String, Expr>) -> Expr {
    if bindings.is_empty() {
        return expr.clone();
    }
    match &expr.kind {
        ExprKind::Identifier(name) => bindings.get(name).cloned().unwrap_or_else(|| expr.clone()),
        ExprKind::Binary { op, left, right } => {
            binary(*op, substitute(left, bindings), substitute(right, bindings))
        }
        ExprKind::Unary { op, operand } => unary(*op, substitute(operand, bindings)),
        ExprKind::Call { callee, args } => call(
            substitute(callee, bindings),
            args.iter().map(|arg| substitute(arg, bindings)).collect(),
        ),
        ExprKind::Member { object, name } => Expr::new(
            ExprKind::Member {
                object: Box::new(substitute(object, bindings)),
                name: name.clone(),
            },
            expr.span,
        ),
        ExprKind::Index { object, index } => Expr::new(
            ExprKind::Index {
                object: Box::new(substitute(object, bindings)),
                index: Box::new(substitute(index, bindings)),
            },
            expr.span,
        ),
        ExprKind::Paren(inner) => Expr::new(
            ExprKind::Paren(Box::new(substitute(inner, bindings))),
            expr.span,
        ),
        ExprKind::Cast { operand, target } => Expr::new(
            ExprKind::Cast {
                operand: Box::new(substitute(operand, bindings)),
                target: target.clone(),
            },
            expr.span,
        ),
        ExprKind::Array(items) => Expr::new(
            ExprKind::Array(
                items
                    .iter()
                    .map(|item| substitute(item, bindings))
                    .collect(),
            ),
            expr.span,
        ),
        _ => expr.clone(),
    }
}
