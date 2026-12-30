use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal};

fn is_zero(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => text.replace('_', "") == "0",
        ExprKind::Paren(inner) => is_zero(inner),
        _ => false,
    }
}

fn is_address_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("addr")
        || lower.contains("pointer")
        || lower == "ptr"
        || lower.ends_with("_ptr")
        || lower.starts_with("ptr_")
        || lower == "buffer"
        || lower.ends_with("_buffer")
        || lower == "buf"
        || lower.ends_with("_buf")
}

fn is_address_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } => is_address_name(name),
        ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => is_address_expr(inner),
        _ => false,
    }
}

fn forbidden_direction(op: BinaryOp, left: &Expr, right: &Expr) -> bool {
    match op {
        BinaryOp::LessEqual | BinaryOp::Greater => is_address_expr(left) && is_zero(right),
        BinaryOp::GreaterEqual | BinaryOp::Less => is_zero(left) && is_address_expr(right),
        _ => false,
    }
}

fn check_expr(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    if let ExprKind::Binary { op, left, right } = &expr.kind
        && forbidden_direction(*op, left, right)
    {
        push(
            ctx,
            out,
            "E0568",
            "signed address validity comparison with zero is forbidden; use `addr == 0` or `addr != 0`"
                .to_owned(),
            expr.span,
            "compare addresses only against zero (`addr == 0` / `addr != 0`): higher-half kernel addresses are negative i64 values",
        );
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _| {
        walk::visit_block(&function.body, &mut |expr| check_expr(ctx, expr, out));
    });
    for test in ctx.program.tests() {
        walk::visit_block(&test.body, &mut |expr| check_expr(ctx, expr, out));
    }
}
