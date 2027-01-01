use super::super::extended::walk;
use super::loop_invariant_invariant::{
    collect_decls_block, collect_decls_stmt, collect_mutations_expr, invariant_expr,
    invariant_flag_call,
};
use super::{Context, each_function, push};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{Block, Expr, ExprKind, Stmt, StmtKind};
use std::collections::BTreeSet;
fn report(
    ctx: &Context<'_>,
    out: &mut Vec<Diagnostic>,
    span: ByteSpan,
    message: String,
    help: &str,
) {
    push(ctx, out, "E0561", message, span, help);
}
fn analyze_loop(
    ctx: &Context<'_>,
    body: &Block,
    extra_mutated: &[String],
    extra_local: &[String],
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    let mut mutated = BTreeSet::new();
    let mut local = BTreeSet::new();
    walk::visit_block(body, &mut |expr| {
        collect_mutations_expr(expr, &mut mutated);
    });
    collect_decls_block(body, &mut local);
    for name in extra_mutated {
        mutated.insert(name.clone());
    }
    for name in extra_local {
        local.insert(name.clone());
    }
    walk::visit_block(body, &mut |expr| {
        if reported.contains(&expr.span.start()) {
            return;
        }
        match &expr.kind {
            ExprKind::If { condition, .. } if invariant_expr(condition, &mutated, &local) => {
                reported.insert(expr.span.start());
                report(
                    ctx,
                    out,
                    expr.span,
                    "loop-invariant `if` condition depends only on values not modified by the loop body".to_owned(),
                    "hoist the branch or its computed result before the loop and use the hoisted value inside",
                );
            }
            ExprKind::Call { .. } if invariant_flag_call(ctx, expr, &mutated, &local) => {
                reported.insert(expr.span.start());
                report(
                    ctx,
                    out,
                    expr.span,
                    "function call inside loop selects sign or multiplier from a loop-invariant flag".to_owned(),
                    "hoist the sign or multiplier selection before the loop (for example `let sign: i64 = if negative { -1 } else { 1 }`) and multiply by it in the loop",
                );
            }
            _ => {}
        }
    });
}
fn scan_expr_blocks(
    ctx: &Context<'_>,
    expr: &Expr,
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    match &expr.kind {
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            scan_block(ctx, then_branch, reported, out);
            if let Some(branch) = else_branch {
                scan_expr_blocks(ctx, branch, reported, out);
            }
        }
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                scan_expr_blocks(ctx, &arm.body, reported, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, reported, out),
        _ => {}
    }
}
fn scan_stmt(
    ctx: &Context<'_>,
    statement: &Stmt,
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    match &statement.kind {
        StmtKind::While { condition, body } => {
            scan_expr_blocks(ctx, condition, reported, out);
            analyze_loop(ctx, body, &[], &[], reported, out);
            scan_block(ctx, body, reported, out);
        }
        StmtKind::ForRange(range) => {
            scan_expr_blocks(ctx, &range.start, reported, out);
            scan_expr_blocks(ctx, &range.end, reported, out);
            let extra = [range.name.clone()];
            analyze_loop(ctx, &range.body, &extra, &extra, reported, out);
            scan_block(ctx, &range.body, reported, out);
        }
        StmtKind::ForC(loop_stmt) => {
            scan_stmt(ctx, &loop_stmt.init, reported, out);
            scan_expr_blocks(ctx, &loop_stmt.condition, reported, out);
            scan_stmt(ctx, &loop_stmt.step, reported, out);
            let mut step_mutations = BTreeSet::new();
            walk::visit_stmt(&loop_stmt.step, &mut |expr| {
                collect_mutations_expr(expr, &mut step_mutations);
            });
            let mut extra_local = Vec::new();
            let mut init_local = BTreeSet::new();
            collect_decls_stmt(&loop_stmt.init, &mut init_local);
            let mut extra_mutated: Vec<String> = step_mutations.into_iter().collect();
            extra_mutated.extend(init_local.iter().cloned());
            extra_local.extend(init_local);
            analyze_loop(
                ctx,
                &loop_stmt.body,
                &extra_mutated,
                &extra_local,
                reported,
                out,
            );
            scan_block(ctx, &loop_stmt.body, reported, out);
        }
        StmtKind::Loop(body) => {
            analyze_loop(ctx, body, &[], &[], reported, out);
            scan_block(ctx, body, reported, out);
        }
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                scan_expr_blocks(ctx, init, reported, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr_blocks(ctx, expr, reported, out),
    }
}
fn scan_block(
    ctx: &Context<'_>,
    block: &Block,
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, reported, out);
    }
}
pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let mut reported = BTreeSet::new();
    each_function(ctx.program, &mut |function, _span| {
        scan_block(ctx, &function.body, &mut reported, out);
    });
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, &mut reported, out);
    }
}
