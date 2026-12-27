use super::{Context, push};
use super::super::extended::walk;
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, ItemKind, Literal};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Key {
    Int(String),
    Text(String),
    Bool(bool),
}

fn key_of(literal: &Literal) -> Option<Key> {
    match literal {
        Literal::Int(text) => Some(Key::Int(text.replace('_', ""))),
        Literal::String(text) | Literal::Char(text) => Some(Key::Text(text.clone())),
        Literal::Bool(value) => Some(Key::Bool(*value)),
        _ => None,
    }
}

fn collect_test_literals(expr: &Expr, keys: &mut BTreeSet<Key>) {
    if let ExprKind::Literal(literal) = &expr.kind
        && let Some(key) = key_of(literal)
    {
        keys.insert(key);
    }
}

fn is_identifier(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::Identifier(_) | ExprKind::Member { .. } | ExprKind::Index { .. }
    )
}

fn literal_side(expr: &Expr) -> Option<Key> {
    match &expr.kind {
        ExprKind::Literal(literal) => key_of(literal),
        ExprKind::Paren(inner) => literal_side(inner),
        _ => None,
    }
}

fn check_expr(ctx: &Context<'_>, expr: &Expr, keys: &BTreeSet<Key>, out: &mut Vec<Diagnostic>) {
    let ExprKind::Binary { op, left, right } = &expr.kind else {
        return;
    };
    if !matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
        return;
    }
    let matched = (is_identifier(left) && literal_side(right).is_some_and(|key| keys.contains(&key)))
        || (is_identifier(right) && literal_side(left).is_some_and(|key| keys.contains(&key)));
    if !matched {
        return;
    }
    let constant = literal_side(right)
        .or_else(|| literal_side(left))
        .map(|key| match key {
            Key::Int(value) => value,
            Key::Text(value) => format!("\"{value}\""),
            Key::Bool(value) => value.to_string(),
        })
        .unwrap_or_default();
    push(
        ctx,
        out,
        "E0528",
        format!(
            "comparison against test constant `{constant}` looks hardcoded to inline test data"
        ),
        expr.span,
        "compute from the input value or express the rule as a general invariant instead of matching a test literal",
    );
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let mut keys = BTreeSet::new();
    for test in ctx.program.tests() {
        walk::visit_block(&test.body, &mut |expr| {
            collect_test_literals(expr, &mut keys)
        });
    }
    if keys.is_empty() {
        return;
    }
    for item in ctx.program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        if function.name == "main" || function.name.starts_with("__bplus_test_") {
            continue;
        }
        walk::visit_block(&function.body, &mut |expr| {
            check_expr(ctx, expr, &keys, out)
        });
    }
}
