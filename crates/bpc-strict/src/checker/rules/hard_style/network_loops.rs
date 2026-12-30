use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{
    AssignOp, BinaryOp, Block, Expr, ExprKind, ItemKind, LetKeyword, Literal, Stmt, StmtKind,
    UnaryOp,
};
use std::collections::BTreeSet;

fn callee_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } => Some(name),
        _ => None,
    }
}

fn is_io_call(name: &str) -> bool {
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

fn is_socket_config(name: &str) -> bool {
    matches!(
        name,
        "net_set_timeout" | "net_set_nonblocking" | "net_iocp_associate"
    )
}

fn root_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name),
        ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => root_name(object),
        ExprKind::Paren(inner) => root_name(inner),
        _ => None,
    }
}

fn cursor_like(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("cursor")
        || lower.contains("offset")
        || lower.contains("position")
        || lower.contains("total")
        || lower.contains("written")
        || lower.contains("received")
        || lower.contains("transferred")
        || matches!(lower.as_str(), "pos" | "at" | "sent")
}

fn constant_name(name: &str, constants: &BTreeSet<String>) -> bool {
    constants.contains(name)
        || (name
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_uppercase())
            && name.chars().any(|ch| ch.is_ascii_uppercase()))
}

fn constant_expr(expr: &Expr, constants: &BTreeSet<String>) -> bool {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(_)) => true,
        ExprKind::Identifier(name) => constant_name(name, constants),
        ExprKind::Paren(inner) => constant_expr(inner, constants),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => constant_expr(operand, constants),
        _ => false,
    }
}

fn constant_increment(
    target: &Expr,
    op: AssignOp,
    value: &Expr,
    constants: &BTreeSet<String>,
) -> bool {
    match op {
        AssignOp::AddAssign => constant_expr(value, constants),
        AssignOp::Assign => {
            let ExprKind::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } = &value.kind
            else {
                return false;
            };
            let target_name = root_name(target);
            let left_root = root_name(left);
            let right_root = root_name(right);
            (left_root == target_name && constant_expr(right, constants))
                || (right_root == target_name && constant_expr(left, constants))
        }
        _ => false,
    }
}

fn collect_constants(ctx: &Context<'_>) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for item in ctx.program.items() {
        if let ItemKind::Global(statement) = &item.kind
            && let StmtKind::Let(binding) = &statement.kind
            && binding.keyword == LetKeyword::Const
        {
            names.insert(binding.name.clone());
        }
    }
    names
}

fn block_uses_io(block: &Block) -> bool {
    let mut used = false;
    walk::visit_block(block, &mut |expr| {
        if let ExprKind::Call { callee, .. } = &expr.kind
            && callee_name(callee).is_some_and(is_io_call)
        {
            used = true;
        }
    });
    used
}

fn check_loop_body(
    ctx: &Context<'_>,
    body: &Block,
    uses_io: bool,
    constants: &BTreeSet<String>,
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    if !uses_io {
        return;
    }
    let has_io = block_uses_io(body);
    walk::visit_block(body, &mut |expr| match &expr.kind {
        ExprKind::Call { callee, .. } => {
            let Some(name) = callee_name(callee) else {
                return;
            };
            if !is_socket_config(name) || !reported.insert(expr.span.start()) {
                return;
            }
            push(
                ctx,
                out,
                "E0563",
                format!("socket configuration `{name}` is called inside a network loop"),
                expr.span,
                "set the socket timeout once before the loop and advance the cursor by the actual I/O result",
            );
        }
        ExprKind::Assign { target, op, value } if has_io => {
            let Some(name) = root_name(target) else {
                return;
            };
            if !cursor_like(name)
                || !constant_increment(target, *op, value, constants)
                || !reported.insert(expr.span.start())
            {
                return;
            }
            push(
                ctx,
                out,
                "E0563",
                format!(
                    "network loop advances `{name}` by a constant instead of the actual sent or received byte count"
                ),
                expr.span,
                "advance the cursor by the `net_send`/`net_recv` result (`offset += sent`) and configure the socket timeout once before the loop",
            );
        }
        _ => {}
    });
}

fn scan_expr_blocks(
    ctx: &Context<'_>,
    expr: &Expr,
    uses_io: bool,
    constants: &BTreeSet<String>,
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    match &expr.kind {
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            scan_block(ctx, then_branch, uses_io, constants, reported, out);
            if let Some(branch) = else_branch {
                scan_expr_blocks(ctx, branch, uses_io, constants, reported, out);
            }
        }
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                scan_expr_blocks(ctx, &arm.body, uses_io, constants, reported, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, uses_io, constants, reported, out),
        _ => {}
    }
}

fn scan_stmt(
    ctx: &Context<'_>,
    statement: &Stmt,
    uses_io: bool,
    constants: &BTreeSet<String>,
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    match &statement.kind {
        StmtKind::While { body, .. } | StmtKind::Loop(body) => {
            check_loop_body(ctx, body, uses_io, constants, reported, out);
            scan_block(ctx, body, uses_io, constants, reported, out);
        }
        StmtKind::ForRange(range) => {
            check_loop_body(ctx, &range.body, uses_io, constants, reported, out);
            scan_block(ctx, &range.body, uses_io, constants, reported, out);
        }
        StmtKind::ForC(loop_stmt) => {
            scan_stmt(ctx, &loop_stmt.init, uses_io, constants, reported, out);
            check_loop_body(ctx, &loop_stmt.body, uses_io, constants, reported, out);
            scan_stmt(ctx, &loop_stmt.step, uses_io, constants, reported, out);
            scan_block(ctx, &loop_stmt.body, uses_io, constants, reported, out);
        }
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                scan_expr_blocks(ctx, init, uses_io, constants, reported, out);
            }
        }
        StmtKind::Expr(expr) => {
            scan_expr_blocks(ctx, expr, uses_io, constants, reported, out);
        }
    }
}

fn scan_block(
    ctx: &Context<'_>,
    block: &Block,
    uses_io: bool,
    constants: &BTreeSet<String>,
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, uses_io, constants, reported, out);
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let constants = collect_constants(ctx);
    each_function(ctx.program, &mut |function, _span| {
        let uses_io = block_uses_io(&function.body);
        let mut reported = BTreeSet::new();
        scan_block(ctx, &function.body, uses_io, &constants, &mut reported, out);
    });
    for test in ctx.program.tests() {
        let uses_io = block_uses_io(&test.body);
        let mut reported = BTreeSet::new();
        scan_block(ctx, &test.body, uses_io, &constants, &mut reported, out);
    }
}
