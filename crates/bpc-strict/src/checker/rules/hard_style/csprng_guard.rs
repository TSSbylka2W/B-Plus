use super::{Context, each_function};
use super::csprng_guard_helpers::{
    check_guard, check_nested, csprng_call, guard_follows, has_csprng_call, report,
};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, Stmt, StmtKind};


fn check_block(ctx: &Context<'_>, block: &Block, out: &mut Vec<Diagnostic>) {
    for (index, statement) in block.statements.iter().enumerate() {
        match &statement.kind {
            StmtKind::Let(binding) => {
                let Some(init) = &binding.init else {
                    continue;
                };
                if let Some(name) = csprng_call(init) {
                    if !guard_follows(ctx, block, index, &binding.name, out) {
                        report(
                            ctx,
                            out,
                            statement.span,
                            &format!(
                                "CSPRNG call `{name}` bound to `{}` is not followed by `if` returning an empty/error value",
                                binding.name
                            ),
                        );
                    }
                } else if has_csprng_call(init) {
                    check_nested(ctx, init, out);
                }
            }
            StmtKind::Expr(expr) => {
                check_expr_statement(ctx, expr, block, index, statement, out);
            }
            StmtKind::ForRange(for_range) => {
                check_nested(ctx, &for_range.start, out);
                check_nested(ctx, &for_range.end, out);
                check_block(ctx, &for_range.body, out);
            }
            StmtKind::ForC(for_c) => {
                check_stmt(ctx, &for_c.init, out);
                check_nested(ctx, &for_c.condition, out);
                check_block(ctx, &for_c.body, out);
            }
            StmtKind::While { condition, body } => {
                check_nested(ctx, condition, out);
                check_block(ctx, body, out);
            }
            StmtKind::Loop(body) => check_block(ctx, body, out),
        }
    }
}

fn check_expr_statement(
    ctx: &Context<'_>,
    expr: &Expr,
    block: &Block,
    index: usize,
    statement: &Stmt,
    out: &mut Vec<Diagnostic>,
) {
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            if has_csprng_call(condition) {
                check_guard(ctx, condition, then_branch, else_branch.as_deref(), out);
            } else {
                check_nested(ctx, condition, out);
            }
            check_block(ctx, then_branch, out);
            if let Some(branch) = else_branch {
                check_expr(ctx, branch, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            if let Some(name) = csprng_call(value) {
                let target_name = match &target.kind {
                    ExprKind::Identifier(name) => Some(name.as_str()),
                    _ => None,
                };
                let guarded = target_name
                    .is_some_and(|target_name| guard_follows(ctx, block, index, target_name, out));
                if !guarded {
                    report(
                        ctx,
                        out,
                        statement.span,
                        &format!("CSPRNG call `{name}` assignment has no immediate failure return"),
                    );
                }
            } else if has_csprng_call(value) {
                check_nested(ctx, value, out);
            }
            check_expr(ctx, target, out);
        }
        ExprKind::Return(Some(value)) if has_csprng_call(value) => {
            check_nested(ctx, value, out);
            report(
                ctx,
                out,
                expr.span,
                "CSPRNG call result is returned directly instead of returning an empty/error value on failure",
            );
        }
        _ => {
            if let Some(name) = csprng_call(expr) {
                report(
                    ctx,
                    out,
                    statement.span,
                    &format!("CSPRNG call `{name}` result is ignored"),
                );
            } else if has_csprng_call(expr) {
                check_nested(ctx, expr, out);
            }
        }
    }
}

fn check_stmt(ctx: &Context<'_>, statement: &Stmt, out: &mut Vec<Diagnostic>) {
    check_block(
        ctx,
        &Block {
            statements: vec![statement.clone()],
            span: statement.span,
        },
        out,
    );
}

fn check_expr(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            if has_csprng_call(condition) {
                check_guard(ctx, condition, then_branch, else_branch.as_deref(), out);
            } else {
                check_nested(ctx, condition, out);
            }
            check_block(ctx, then_branch, out);
            if let Some(branch) = else_branch {
                check_expr(ctx, branch, out);
            }
        }
        ExprKind::Block(block) => check_block(ctx, block, out),
        ExprKind::Match { scrutinee, arms } => {
            check_nested(ctx, scrutinee, out);
            for arm in arms {
                check_expr(ctx, &arm.body, out);
            }
        }
        ExprKind::Call { callee, args } => {
            if let Some(name) = csprng_call(expr) {
                report(
                    ctx,
                    out,
                    expr.span,
                    &format!(
                        "CSPRNG call `{name}` inside an expression has no immediate failure return"
                    ),
                );
                return;
            }
            check_expr(ctx, callee, out);
            for arg in args {
                check_expr(ctx, arg, out);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            check_expr(ctx, left, out);
            check_expr(ctx, right, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. } => check_expr(ctx, operand, out),
        ExprKind::Member { object, .. } => check_expr(ctx, object, out),
        ExprKind::Index { object, index } => {
            check_expr(ctx, object, out);
            check_expr(ctx, index, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                check_expr(ctx, element, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => check_expr(ctx, element, out),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                check_expr(ctx, &field.value, out);
            }
        }
        ExprKind::Return(Some(value)) => check_expr(ctx, value, out),
        _ => {}
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _| {
        check_block(ctx, &function.body, out);
    });
}
