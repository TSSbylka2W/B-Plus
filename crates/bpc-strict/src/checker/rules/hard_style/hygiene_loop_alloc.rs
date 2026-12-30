use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, Stmt, StmtKind};

const ALLOC_CALLS: [&str; 5] = [
    "mem_alloc",
    "mem_alloc_zeroed",
    "__bpc_arena_alloc",
    "str_concat",
    "i64_to_string",
];

fn alloc_call_name(expr: &Expr) -> Option<&str> {
    let ExprKind::Call { callee, .. } = &expr.kind else {
        return None;
    };
    let ExprKind::Identifier(name) = &callee.kind else {
        return None;
    };
    ALLOC_CALLS
        .contains(&name.as_str())
        .then_some(name.as_str())
}

fn scan_expr(ctx: &Context<'_>, expr: &Expr, in_loop: bool, out: &mut Vec<Diagnostic>) {
    if in_loop && let Some(name) = alloc_call_name(expr) {
        push(
            ctx,
            out,
            "E0548",
            format!("allocation or string concat `{name}` inside a loop is forbidden"),
            expr.span,
            "preallocate one buffer before the loop and fill it in place; never allocate per iteration",
        );
    }
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            scan_expr(ctx, left, in_loop, out);
            scan_expr(ctx, right, in_loop, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => scan_expr(ctx, operand, in_loop, out),
        ExprKind::Call { callee, args } => {
            scan_expr(ctx, callee, in_loop, out);
            for argument in args {
                scan_expr(ctx, argument, in_loop, out);
            }
        }
        ExprKind::Index { object, index } => {
            scan_expr(ctx, object, in_loop, out);
            scan_expr(ctx, index, in_loop, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr(ctx, element, in_loop, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => scan_expr(ctx, element, in_loop, out),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(ctx, &field.value, in_loop, out);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr(ctx, condition, in_loop, out);
            scan_block(ctx, then_branch, in_loop, out);
            if let Some(branch) = else_branch {
                scan_expr(ctx, branch, in_loop, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(ctx, scrutinee, in_loop, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr(ctx, guard, in_loop, out);
                }
                scan_expr(ctx, &arm.body, in_loop, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, in_loop, out),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(ctx, start, in_loop, out);
            }
            if let Some(end) = end {
                scan_expr(ctx, end, in_loop, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr(ctx, target, in_loop, out);
            scan_expr(ctx, value, in_loop, out);
        }
        ExprKind::Return(Some(value)) => scan_expr(ctx, value, in_loop, out),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            scan_expr(ctx, inner, in_loop, out);
        }
        ExprKind::Literal(_)
        | ExprKind::Identifier(_)
        | ExprKind::Return(None)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Sizeof(_)
        | ExprKind::Alignof(_) => {}
    }
}

fn scan_stmt(ctx: &Context<'_>, statement: &Stmt, in_loop: bool, out: &mut Vec<Diagnostic>) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                scan_expr(ctx, init, in_loop, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(ctx, expr, in_loop, out),
        StmtKind::ForRange(range) => {
            scan_expr(ctx, &range.start, in_loop, out);
            scan_expr(ctx, &range.end, in_loop, out);
            scan_block(ctx, &range.body, true, out);
        }
        StmtKind::ForC(loop_stmt) => {
            scan_stmt(ctx, &loop_stmt.init, in_loop, out);
            scan_expr(ctx, &loop_stmt.condition, in_loop, out);
            scan_stmt(ctx, &loop_stmt.step, in_loop, out);
            scan_block(ctx, &loop_stmt.body, true, out);
        }
        StmtKind::While { condition, body } => {
            scan_expr(ctx, condition, in_loop, out);
            scan_block(ctx, body, true, out);
        }
        StmtKind::Loop(body) => scan_block(ctx, body, true, out),
    }
}

fn scan_block(ctx: &Context<'_>, block: &Block, in_loop: bool, out: &mut Vec<Diagnostic>) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, in_loop, out);
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _span| {
        scan_block(ctx, &function.body, false, out);
    });
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, false, out);
    }
}
