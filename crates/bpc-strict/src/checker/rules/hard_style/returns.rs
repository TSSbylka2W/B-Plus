use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, Stmt, StmtKind};
use bpc_typecheck::Ty;

fn call_result_ignored(ctx: &Context<'_>, expr: &Expr) -> bool {
    let ExprKind::Call { .. } = &expr.kind else {
        return false;
    };
    !matches!(ctx.checked.ty_of_expr(expr), Some(Ty::Void) | None)
}

fn scan_expr(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    match &expr.kind {
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            scan_block(ctx, then_branch, out);
            if let Some(branch) = else_branch {
                scan_expr(ctx, branch, out);
            }
        }
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                scan_expr(ctx, &arm.body, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, out),
        ExprKind::Paren(inner) => scan_expr(ctx, inner, out),
        _ => {}
    }
}

fn scan_stmt(ctx: &Context<'_>, statement: &Stmt, out: &mut Vec<Diagnostic>) {
    match &statement.kind {
        StmtKind::Expr(expr) => {
            if call_result_ignored(ctx, expr) {
                push(
                    ctx,
                    out,
                    "E0527",
                    "return value of a non-void function call is ignored".to_owned(),
                    expr.span,
                    "bind the result and check it, return it, or propagate the error with `?`",
                );
            }
            scan_expr(ctx, expr, out);
        }
        StmtKind::ForRange(for_range) => scan_block(ctx, &for_range.body, out),
        StmtKind::ForC(for_c) => scan_block(ctx, &for_c.body, out),
        StmtKind::While { body, .. } => scan_block(ctx, body, out),
        StmtKind::Loop(body) => scan_block(ctx, body, out),
        StmtKind::Let(_) => {}
    }
}

fn scan_block(ctx: &Context<'_>, block: &Block, out: &mut Vec<Diagnostic>) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, out);
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        if let bpc_parser::ast::ItemKind::Function(function) = &item.kind {
            scan_block(ctx, &function.body, out);
        }
    }
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, out);
    }
}
