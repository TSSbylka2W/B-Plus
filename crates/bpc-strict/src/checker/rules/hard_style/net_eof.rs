use super::super::extended::walk;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Block, Expr, ExprKind, Literal, Stmt, StmtKind, UnaryOp};
use std::collections::BTreeSet;

fn callee_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } => Some(name),
        _ => None,
    }
}

fn is_read_call(expr: &Expr) -> bool {
    let ExprKind::Call { callee, .. } = &expr.kind else {
        return false;
    };
    callee_name(callee).is_some_and(|name| {
        matches!(
            name,
            "net_recv" | "raw_net_recv" | "io_uring_recv" | "rio_recv"
        )
    })
}

fn candidate_name(name: &str) -> bool {
    matches!(name, "got" | "n")
}

fn integer_literal(expr: &Expr) -> Option<u128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => crate::literal::parse_integer(text),
        ExprKind::Paren(inner) => integer_literal(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => integer_literal(operand).map(|value| (!value).wrapping_neg()),
        _ => None,
    }
}

fn is_zero(expr: &Expr) -> bool {
    integer_literal(expr) == Some(0)
}

fn collect_expr_lets(expr: &Expr, names: &mut BTreeSet<String>) {
    match &expr.kind {
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            collect_block_lets(then_branch, names);
            if let Some(branch) = else_branch {
                collect_expr_lets(branch, names);
            }
        }
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                collect_expr_lets(&arm.body, names);
            }
        }
        ExprKind::Block(block) => collect_block_lets(block, names),
        _ => {}
    }
}

fn collect_block_lets(block: &Block, names: &mut BTreeSet<String>) {
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::Let(binding) => {
                if candidate_name(&binding.name) && binding.init.as_ref().is_some_and(is_read_call)
                {
                    names.insert(binding.name.clone());
                }
                if let Some(init) = &binding.init {
                    collect_expr_lets(init, names);
                }
            }
            StmtKind::Expr(expr) => collect_expr_lets(expr, names),
            StmtKind::While { body, .. } | StmtKind::Loop(body) => {
                collect_block_lets(body, names);
            }
            StmtKind::ForRange(range) => collect_block_lets(&range.body, names),
            StmtKind::ForC(loop_stmt) => {
                collect_block_lets(&loop_stmt.body, names);
            }
        }
    }
}

fn collect_read_variables(body: &Block) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    collect_block_lets(body, &mut names);
    walk::visit_block(body, &mut |expr| {
        if let ExprKind::Assign { target, value, .. } = &expr.kind
            && let ExprKind::Identifier(name) = &target.kind
            && candidate_name(name)
            && is_read_call(value)
        {
            names.insert(name.clone());
        }
    });
    names
}

fn zero_comparison(expr: &Expr, names: &BTreeSet<String>) -> Option<String> {
    match &expr.kind {
        ExprKind::Paren(inner) => zero_comparison(inner, names),
        ExprKind::Binary {
            op: BinaryOp::Equal | BinaryOp::LessEqual,
            left,
            right,
        } => {
            if let ExprKind::Identifier(name) = &left.kind
                && names.contains(name)
                && is_zero(right)
            {
                return Some(name.clone());
            }
            if let ExprKind::Identifier(name) = &right.kind
                && names.contains(name)
                && is_zero(left)
            {
                return Some(name.clone());
            }
            None
        }
        _ => None,
    }
}

fn immediate_exit(block: &Block) -> bool {
    let Some(first) = block.statements.first() else {
        return false;
    };
    match &first.kind {
        StmtKind::Expr(expr) => matches!(&expr.kind, ExprKind::Return(_) | ExprKind::Break),
        _ => false,
    }
}

fn check_loop(
    ctx: &Context<'_>,
    body: &Block,
    reported: &mut BTreeSet<u32>,
    out: &mut Vec<Diagnostic>,
) {
    let names = collect_read_variables(body);
    if names.is_empty() {
        return;
    }
    walk::visit_block(body, &mut |expr| {
        let ExprKind::If {
            condition,
            then_branch,
            ..
        } = &expr.kind
        else {
            return;
        };
        let Some(name) = zero_comparison(condition, &names) else {
            return;
        };
        if immediate_exit(then_branch) || !reported.insert(expr.span.start()) {
            return;
        }
        push(
            ctx,
            out,
            "E0567",
            format!(
                "`{name} == 0` (EOF) branch must return or break immediately instead of continuing the network loop"
            ),
            expr.span,
            "treat 0 as strict EOF: `if got == 0 { return NET_IO_ERROR }`; retry only on `got == NET_WOULD_BLOCK` (-2) and return immediately on any other negative result",
        );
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
            scan_stmt(ctx, &loop_stmt.step, reported, out);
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
