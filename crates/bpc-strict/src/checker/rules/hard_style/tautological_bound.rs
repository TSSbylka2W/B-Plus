use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Limit {
    Min,
    Max,
}

fn strip(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) => strip(inner),
        _ => expr,
    }
}

fn limit_kind(expr: &Expr) -> Option<Limit> {
    let ExprKind::Identifier(name) = &strip(expr).kind else {
        return None;
    };
    let tail = name.rsplit("::").next().unwrap_or(name);
    let tail = tail.strip_prefix("__builtin_").unwrap_or(tail);
    match tail {
        "I8_MIN" | "I16_MIN" | "I32_MIN" | "I64_MIN" | "I64_MIN_VALUE" | "INT64_MIN"
        | "ISIZE_MIN" => Some(Limit::Min),
        "I8_MAX" | "I16_MAX" | "I32_MAX" | "I64_MAX" | "I64_MAX_VALUE" | "INT64_MAX"
        | "ISIZE_MAX" | "U8_MAX" | "U16_MAX" | "U32_MAX" | "U64_MAX" | "USIZE_MAX" => {
            Some(Limit::Max)
        }
        _ => None,
    }
}

fn flip(op: BinaryOp) -> BinaryOp {
    match op {
        BinaryOp::Less => BinaryOp::Greater,
        BinaryOp::LessEqual => BinaryOp::GreaterEqual,
        BinaryOp::Greater => BinaryOp::Less,
        BinaryOp::GreaterEqual => BinaryOp::LessEqual,
        BinaryOp::Equal => BinaryOp::Equal,
        BinaryOp::NotEqual => BinaryOp::NotEqual,
        other => other,
    }
}

fn tautological(op: BinaryOp, limit: Limit) -> Option<&'static str> {
    match (op, limit) {
        (BinaryOp::Less, Limit::Min) | (BinaryOp::Greater, Limit::Max) => Some("always false"),
        (BinaryOp::GreaterEqual, Limit::Min) | (BinaryOp::LessEqual, Limit::Max) => {
            Some("always true")
        }
        _ => None,
    }
}

fn check_expr(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    if let ExprKind::Binary { op, left, right } = &expr.kind {
        if limit_kind(left).is_none()
            && let Some(limit) = limit_kind(right)
            && let Some(truth) = tautological(*op, limit)
        {
            push(
                ctx,
                out,
                "E0582",
                format!("tautological bounds check against an absolute type limit is {truth}"),
                expr.span,
                "remove the check against the absolute type limit: compare against a meaningful business/range bound instead",
            );
        } else if let Some(limit) = limit_kind(left)
            && limit_kind(right).is_none()
            && let Some(truth) = tautological(flip(*op), limit)
        {
            push(
                ctx,
                out,
                "E0582",
                format!("tautological bounds check against an absolute type limit is {truth}"),
                expr.span,
                "remove the check against the absolute type limit: compare against a meaningful business/range bound instead",
            );
        }
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _| {
        walk::visit_block(&function.body, &mut |expr| check_expr(ctx, expr, out));
    });
}
