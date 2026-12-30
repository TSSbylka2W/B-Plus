use super::{Context, each_function, push};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{BinaryOp, Block, Expr, ExprKind, Stmt, StmtKind};

struct Bound<'a> {
    left: String,
    right: &'a Expr,
}

fn comparisons<'a>(expr: &'a Expr, out: &mut Vec<Bound<'a>>) {
    match &expr.kind {
        ExprKind::Paren(inner) => comparisons(inner, out),
        ExprKind::Binary {
            op: BinaryOp::LogicalAnd,
            left,
            right,
        } => {
            comparisons(left, out);
            comparisons(right, out);
        }
        ExprKind::Binary {
            op: BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual,
            left,
            right,
        } => {
            if let ExprKind::Identifier(name) = &left.kind {
                out.push(Bound {
                    left: name.clone(),
                    right,
                });
            }
        }
        _ => {}
    }
}

fn bound_name(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } => Some(name.clone()),
        _ => None,
    }
}

fn step_bound(bound: &Bound<'_>) -> bool {
    let left = bound.left.to_ascii_lowercase();
    let right = bound_name(bound.right)
        .unwrap_or_default()
        .to_ascii_lowercase();
    left.contains("step")
        || left.contains("fuse")
        || left.contains("guard")
        || left.contains("attempt")
        || right.contains("max")
        || right.contains("limit")
        || right.contains("step")
        || right.contains("fuse")
}

fn limiting_pair(condition: &Expr) -> Option<(String, String)> {
    let mut bounds = Vec::new();
    comparisons(condition, &mut bounds);
    if bounds.len() < 2 {
        return None;
    }
    let step = bounds.iter().find(|bound| step_bound(bound))?;
    let other = bounds
        .iter()
        .find(|bound| bound.left != step.left && !step_bound(bound));
    let other = other?;
    Some((other.left.clone(), step.left.clone()))
}

fn expr_mentions(expr: &Expr, names: &[&str]) -> bool {
    let mut found = false;
    super::super::extended::walk::visit_expr(expr, &mut |inner| match &inner.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. }
            if names.contains(&name.as_str()) =>
        {
            found = true;
        }
        _ => {}
    });
    found
}

fn is_guard_statement(statement: &Stmt, names: &[&str]) -> bool {
    let StmtKind::Expr(expr) = &statement.kind else {
        return false;
    };
    let ExprKind::If { condition, .. } = &expr.kind else {
        return false;
    };
    expr_mentions(condition, names)
}

fn report(ctx: &Context<'_>, out: &mut Vec<Diagnostic>, span: ByteSpan, index: &str, step: &str) {
    let help = format!(
        "add `if {index} < length {{ return err }}` immediately after the loop (or an explicit error/truncation exit when `{step}` reaches its limit)"
    );
    push(
        ctx,
        out,
        "E0560",
        format!(
            "step-limited `while` loop on `{index}` and `{step}` has no residual tail guard after the loop"
        ),
        span,
        &help,
    );
}

fn scan_block(ctx: &Context<'_>, block: &Block, out: &mut Vec<Diagnostic>) {
    for (position, statement) in block.statements.iter().enumerate() {
        if let StmtKind::While { condition, body } = &statement.kind {
            if let Some((index, step)) = limiting_pair(condition) {
                let names = [index.as_str(), step.as_str()];
                let guarded = block
                    .statements
                    .get(position + 1)
                    .is_some_and(|next| is_guard_statement(next, &names));
                if !guarded {
                    report(ctx, out, statement.span, &index, &step);
                }
            }
            scan_block(ctx, body, out);
            continue;
        }
        scan_stmt(ctx, statement, out);
    }
}

fn scan_stmt(ctx: &Context<'_>, statement: &Stmt, out: &mut Vec<Diagnostic>) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                scan_expr(ctx, init, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(ctx, expr, out),
        StmtKind::ForRange(range) => {
            scan_expr(ctx, &range.start, out);
            scan_expr(ctx, &range.end, out);
            scan_block(ctx, &range.body, out);
        }
        StmtKind::ForC(loop_stmt) => {
            scan_stmt(ctx, &loop_stmt.init, out);
            scan_expr(ctx, &loop_stmt.condition, out);
            scan_stmt(ctx, &loop_stmt.step, out);
            scan_block(ctx, &loop_stmt.body, out);
        }
        StmtKind::While { condition, body } => {
            scan_expr(ctx, condition, out);
            scan_block(ctx, body, out);
        }
        StmtKind::Loop(body) => scan_block(ctx, body, out),
    }
}

fn scan_expr(ctx: &Context<'_>, expr: &Expr, out: &mut Vec<Diagnostic>) {
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr(ctx, condition, out);
            scan_block(ctx, then_branch, out);
            if let Some(branch) = else_branch {
                scan_expr(ctx, branch, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(ctx, scrutinee, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr(ctx, guard, out);
                }
                scan_expr(ctx, &arm.body, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, out),
        ExprKind::Binary { left, right, .. } => {
            scan_expr(ctx, left, out);
            scan_expr(ctx, right, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => scan_expr(ctx, operand, out),
        ExprKind::Call { callee, args } => {
            scan_expr(ctx, callee, out);
            for arg in args {
                scan_expr(ctx, arg, out);
            }
        }
        ExprKind::Index { object, index } => {
            scan_expr(ctx, object, out);
            scan_expr(ctx, index, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr(ctx, element, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => scan_expr(ctx, element, out),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(ctx, &field.value, out);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(ctx, start, out);
            }
            if let Some(end) = end {
                scan_expr(ctx, end, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr(ctx, target, out);
            scan_expr(ctx, value, out);
        }
        ExprKind::Return(Some(value)) => scan_expr(ctx, value, out),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            scan_expr(ctx, inner, out);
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

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _span| {
        scan_block(ctx, &function.body, out);
    });
    for test in ctx.program.tests() {
        scan_block(ctx, &test.body, out);
    }
}
