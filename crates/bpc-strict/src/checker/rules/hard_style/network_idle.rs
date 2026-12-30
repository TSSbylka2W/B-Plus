use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{AssignOp, BinaryOp, Block, Expr, ExprKind, Stmt, StmtKind};
use std::collections::BTreeSet;

fn callee_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } => Some(name),
        _ => None,
    }
}

fn is_network_io(name: &str) -> bool {
    matches!(
        name,
        "net_send"
            | "net_recv"
            | "raw_net_send"
            | "raw_net_recv"
            | "io_uring_send"
            | "io_uring_recv"
            | "rio_send"
            | "rio_recv"
    )
}

fn block_has_io(block: &Block) -> bool {
    let mut found = false;
    walk::visit_block(block, &mut |expr| {
        if let ExprKind::Call { callee, .. } = &expr.kind
            && callee_name(callee).is_some_and(is_network_io)
        {
            found = true;
        }
    });
    found
}

fn counter_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("idle")
        || lower.contains("fuse")
        || lower.contains("attempt")
        || lower.contains("progress")
        || lower.contains("spin")
        || matches!(lower.as_str(), "steps" | "retries" | "retry")
}

fn root_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name),
        ExprKind::Paren(inner) => root_name(inner),
        _ => None,
    }
}

fn adds_target(target: &str, value: &Expr) -> bool {
    let ExprKind::Binary {
        op: BinaryOp::Add,
        left,
        right,
    } = &value.kind
    else {
        return false;
    };
    root_name(left) == Some(target) || root_name(right) == Some(target)
}

fn counter_increment(statement: &Stmt) -> Option<(String, u32)> {
    let StmtKind::Expr(expr) = &statement.kind else {
        return None;
    };
    let ExprKind::Assign { target, op, value } = &expr.kind else {
        return None;
    };
    let ExprKind::Identifier(name) = &target.kind else {
        return None;
    };
    if !counter_name(name) {
        return None;
    }
    let increments = match op {
        AssignOp::AddAssign => true,
        AssignOp::Assign => adds_target(name, value),
        _ => false,
    };
    increments.then(|| (name.clone(), expr.span.start()))
}

fn check_loop(
    ctx: &Context<'_>,
    body: &Block,
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    if !block_has_io(body) {
        return;
    }
    for statement in &body.statements {
        let Some((name, start)) = counter_increment(statement) else {
            continue;
        };
        if !reported.insert(start) {
            continue;
        }
        push(
            ctx,
            out,
            "E0564",
            format!(
                "idle/progress fuse counter `{name}` is incremented unconditionally in a network loop"
            ),
            statement.span,
            "reset the idle counter on real I/O progress (`if got > 0 { offset += got; idle_steps = 0 } else { idle_steps += 1 }`) or increment it only in the timeout branch",
        );
    }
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
        StmtKind::While { body, .. } | StmtKind::Loop(body) => {
            check_loop(ctx, body, reported, out);
            scan_block(ctx, body, reported, out);
        }
        StmtKind::ForRange(range) => {
            check_loop(ctx, &range.body, reported, out);
            scan_block(ctx, &range.body, reported, out);
        }
        StmtKind::ForC(loop_stmt) => {
            check_loop(ctx, &loop_stmt.body, reported, out);
            scan_stmt(ctx, &loop_stmt.init, reported, out);
            scan_block(ctx, &loop_stmt.body, reported, out);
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
