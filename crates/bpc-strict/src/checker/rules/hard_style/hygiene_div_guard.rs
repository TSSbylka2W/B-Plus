use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Block, Expr, ExprKind, Literal, StmtKind, UnaryOp};
use std::collections::BTreeSet;

fn integer_value(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            crate::literal::parse_integer(text).and_then(|value| i128::try_from(value).ok())
        }
        ExprKind::Paren(inner) => integer_value(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => integer_value(operand).and_then(i128::checked_neg),
        _ => None,
    }
}

fn identifier(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name.as_str()),
        ExprKind::Paren(inner) => identifier(inner),
        _ => None,
    }
}

fn zero_compare_guard(left: &Expr, right: &Expr) -> BTreeSet<String> {
    let mut guards = BTreeSet::new();
    if integer_value(right) == Some(0)
        && let Some(name) = identifier(left)
    {
        guards.insert(name.to_owned());
    }
    if integer_value(left) == Some(0)
        && let Some(name) = identifier(right)
    {
        guards.insert(name.to_owned());
    }
    guards
}

fn range_guard(op: BinaryOp, left: &Expr, right: &Expr) -> BTreeSet<String> {
    let mut guards = BTreeSet::new();
    if let (Some(name), Some(value)) = (identifier(left), integer_value(right)) {
        let keep = match op {
            BinaryOp::Greater => value >= 0,
            BinaryOp::Less => value <= 0,
            BinaryOp::GreaterEqual => value >= 1,
            BinaryOp::LessEqual => value <= -1,
            _ => false,
        };
        if keep {
            guards.insert(name.to_owned());
        }
    }
    if let (Some(value), Some(name)) = (integer_value(left), identifier(right)) {
        let keep = match op {
            BinaryOp::Greater => value <= 0,
            BinaryOp::Less => value >= 0,
            BinaryOp::GreaterEqual => value <= -1,
            BinaryOp::LessEqual => value >= 1,
            _ => false,
        };
        if keep {
            guards.insert(name.to_owned());
        }
    }
    guards
}

pub(super) fn guards_for(expr: &Expr, truth: bool) -> BTreeSet<String> {
    match &expr.kind {
        ExprKind::Paren(inner) => guards_for(inner, truth),
        ExprKind::Unary {
            op: UnaryOp::Not,
            operand,
        } => guards_for(operand, !truth),
        ExprKind::Binary {
            op: BinaryOp::LogicalAnd,
            left,
            right,
        } => {
            if truth {
                let mut guards = guards_for(left, true);
                guards.extend(guards_for(right, true));
                guards
            } else {
                BTreeSet::new()
            }
        }
        ExprKind::Binary {
            op: BinaryOp::LogicalOr,
            left,
            right,
        } => {
            if truth {
                let first = guards_for(left, true);
                let second = guards_for(right, true);
                first.intersection(&second).cloned().collect()
            } else {
                let mut guards = guards_for(left, false);
                guards.extend(guards_for(right, false));
                guards
            }
        }
        ExprKind::Binary { op, left, right } => match (op, truth) {
            (BinaryOp::NotEqual, true) | (BinaryOp::Equal, false) => {
                zero_compare_guard(left, right)
            }
            (
                BinaryOp::Greater | BinaryOp::Less | BinaryOp::GreaterEqual | BinaryOp::LessEqual,
                true,
            ) => range_guard(*op, left, right),
            (
                BinaryOp::Greater | BinaryOp::Less | BinaryOp::GreaterEqual | BinaryOp::LessEqual,
                false,
            ) => {
                let flipped = match op {
                    BinaryOp::Greater => BinaryOp::LessEqual,
                    BinaryOp::Less => BinaryOp::GreaterEqual,
                    BinaryOp::GreaterEqual => BinaryOp::Less,
                    BinaryOp::LessEqual => BinaryOp::Greater,
                    _ => return BTreeSet::new(),
                };
                range_guard(flipped, left, right)
            }
            _ => BTreeSet::new(),
        },
        _ => BTreeSet::new(),
    }
}

pub(super) fn safe_denominator(
    expr: &Expr,
    safe: &BTreeSet<String>,
    constants: &BTreeSet<String>,
) -> bool {
    if let Some(value) = integer_value(expr) {
        return value != 0;
    }
    match &expr.kind {
        ExprKind::Paren(inner) => safe_denominator(inner, safe, constants),
        ExprKind::Identifier(name) => safe.contains(name) || constants.contains(name),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        }
        | ExprKind::Cast { operand, .. } => safe_denominator(operand, safe, constants),
        ExprKind::Sizeof(_) | ExprKind::Alignof(_) => true,
        _ => false,
    }
}

pub(super) fn report(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    push(
        ctx,
        out,
        "E0553",
        "division or remainder by a variable denominator is not proven nonzero".to_owned(),
        expr.span,
        "guard the denominator first with `if denominator == 0 { return ... }` or `assert(denominator != 0)`",
    );
}

pub(super) fn block_terminates(block: &Block) -> bool {
    block
        .statements
        .iter()
        .any(|statement| match &statement.kind {
            StmtKind::Expr(expr) => expr_terminates(expr),
            StmtKind::Let(binding) => binding.init.as_ref().is_some_and(expr_terminates),
            StmtKind::ForRange(range) => block_terminates(&range.body),
            StmtKind::ForC(loop_stmt) => block_terminates(&loop_stmt.body),
            StmtKind::While { body, .. } | StmtKind::Loop(body) => block_terminates(body),
        })
}

pub(super) fn expr_terminates(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Return(_) | ExprKind::Break | ExprKind::Continue => true,
        ExprKind::Block(block) => block_terminates(block),
        ExprKind::If {
            then_branch,
            else_branch: Some(branch),
            ..
        } => block_terminates(then_branch) && expr_terminates(branch),
        ExprKind::Paren(inner) => expr_terminates(inner),
        _ => false,
    }
}
