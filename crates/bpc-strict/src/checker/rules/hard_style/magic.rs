use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{
    Block, Expr, ExprKind, ItemKind, Literal, MatchArm, SizeofOperand, Stmt, StmtKind, UnaryOp,
};

const ALLOWED: [u128; 8] = [0, 1, 2, 4, 8, 16, 32, 64];
const ALLOWED_FLOAT: [f64; 8] = [0.0, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0];

fn allowed_integer(text: &str) -> bool {
    crate::literal::parse_integer(text).is_some_and(|value| ALLOWED.contains(&value))
}

fn allowed_float(text: &str) -> bool {
    text.parse::<f64>()
        .is_ok_and(|value| ALLOWED_FLOAT.contains(&value) && value.fract() == 0.0)
}

fn check_literal(ctx: &Context<'_>, expr: &Expr, place: &str, out: &mut Vec<Diagnostic>) {
    let text = match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            if allowed_integer(text) {
                return;
            }
            text.clone()
        }
        ExprKind::Literal(Literal::Float(text)) => {
            if allowed_float(text) {
                return;
            }
            text.clone()
        }
        _ => return,
    };
    push(
        ctx,
        out,
        "E0534",
        format!("magic number `{text}` in {place} must be a named constant"),
        expr.span,
        &format!(
            "declare `const UPPER_SNAKE: i64 = {text}` (or a named dimension) and reference the constant instead of the literal"
        ),
    );
}

fn scan_match_arm(ctx: &Context<'_>, arm: &MatchArm, restricted: bool, out: &mut Vec<Diagnostic>) {
    if let Some(guard) = &arm.guard {
        scan_expr(ctx, guard, true, out);
    }
    scan_expr(ctx, &arm.body, restricted, out);
}

fn scan_expr(ctx: &Context<'_>, expr: &Expr, restricted: bool, out: &mut Vec<Diagnostic>) {
    if restricted {
        if let ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } = &expr.kind
            && let ExprKind::Literal(Literal::Int(text)) = &operand.kind
            && ALLOWED.contains(&crate::literal::parse_integer(text).unwrap_or(u128::MAX))
        {
            return;
        }
        check_literal(ctx, expr, "logic", out);
    }
    match &expr.kind {
        ExprKind::Literal(_) | ExprKind::Identifier(_) | ExprKind::Break | ExprKind::Continue => {}
        ExprKind::Binary { left, right, .. } => {
            scan_expr(ctx, left, restricted, out);
            scan_expr(ctx, right, restricted, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Try(operand) => scan_expr(ctx, operand, restricted, out),
        ExprKind::Call { callee, args } => {
            scan_expr(ctx, callee, false, out);
            for arg in args {
                scan_expr(ctx, arg, false, out);
            }
        }
        ExprKind::Member { object, .. } => scan_expr(ctx, object, restricted, out),
        ExprKind::Index { object, index } => {
            scan_expr(ctx, object, false, out);
            scan_expr(ctx, index, true, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr(ctx, element, false, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => scan_expr(ctx, element, false, out),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(ctx, &field.value, false, out);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr(ctx, condition, true, out);
            scan_block(ctx, then_branch, false, out);
            if let Some(branch) = else_branch {
                scan_expr(ctx, branch, restricted, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(ctx, scrutinee, restricted, out);
            for arm in arms {
                scan_match_arm(ctx, arm, restricted, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, false, out),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(ctx, start, restricted, out);
            }
            if let Some(end) = end {
                scan_expr(ctx, end, restricted, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr(ctx, target, false, out);
            scan_expr(ctx, value, false, out);
        }
        ExprKind::Return(value) => {
            if let Some(value) = value {
                scan_expr(ctx, value, false, out);
            }
        }
        ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => {
            if let SizeofOperand::Expr(inner) = operand {
                scan_expr(ctx, inner, false, out);
            }
        }
    }
}

fn scan_loop_body(ctx: &Context<'_>, body: &Block, out: &mut Vec<Diagnostic>) {
    scan_block(ctx, body, false, out);
}

fn scan_stmt(ctx: &Context<'_>, statement: &Stmt, out: &mut Vec<Diagnostic>) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &let_stmt.init {
                scan_expr(ctx, init, false, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(ctx, expr, false, out),
        StmtKind::ForRange(for_range) => {
            scan_expr(ctx, &for_range.start, true, out);
            scan_expr(ctx, &for_range.end, true, out);
            scan_loop_body(ctx, &for_range.body, out);
        }
        StmtKind::ForC(for_c) => {
            scan_stmt(ctx, &for_c.init, out);
            scan_expr(ctx, &for_c.condition, true, out);
            scan_stmt(ctx, &for_c.step, out);
            scan_loop_body(ctx, &for_c.body, out);
        }
        StmtKind::While { condition, body } => {
            scan_expr(ctx, condition, true, out);
            scan_loop_body(ctx, body, out);
        }
        StmtKind::Loop(body) => scan_loop_body(ctx, body, out),
    }
}

fn scan_block(ctx: &Context<'_>, block: &Block, _restricted: bool, out: &mut Vec<Diagnostic>) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, out);
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            scan_block(ctx, &function.body, false, out);
        }
    }
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, false, out);
    }
}
