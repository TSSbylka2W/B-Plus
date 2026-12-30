use super::shift_ops_facts::{
    Facts, facts_for, identifier, int_literal, is_i64, limit_for, nonneg_expr, strip,
};
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{AssignOp, BinaryOp, Block, Expr, ExprKind, Stmt, StmtKind};

fn check_expr(
    ctx: &Context<'_>,
    expr: &Expr,
    facts: &Facts,
    masked: bool,
    out: &mut Vec<Diagnostic>,
) {
    match &expr.kind {
        ExprKind::Binary {
            op: BinaryOp::BitAnd,
            left,
            right,
        } => {
            let left_shift = matches!(
                &strip(left).kind,
                ExprKind::Binary {
                    op: BinaryOp::ShiftRight,
                    ..
                }
            );
            let right_shift = matches!(
                &strip(right).kind,
                ExprKind::Binary {
                    op: BinaryOp::ShiftRight,
                    ..
                }
            );
            check_expr(ctx, left, facts, left_shift, out);
            check_expr(ctx, right, facts, right_shift, out);
            return;
        }
        ExprKind::Binary {
            op: BinaryOp::ShiftRight,
            left,
            right,
        } => {
            if !masked
                && is_i64(ctx, left)
                && !nonneg_expr(left, facts)
                && int_literal(right).is_none_or(|amount| amount > 0)
            {
                push(
                    ctx,
                    out,
                    "E0569",
                    "right shift on signed i64 without a bit mask or proven non-negative value"
                        .to_owned(),
                    expr.span,
                    "wrap the unpacking shift in a mask: `(value >> shift) & MASK`, or declare value as `i64[0..MAX]` / guard `value >= 0`",
                );
            }
        }
        ExprKind::Binary {
            op: BinaryOp::ShiftLeft,
            left,
            right,
        } => {
            check_left_shift(ctx, expr, left, right, facts, out);
        }
        ExprKind::Assign {
            target,
            op: AssignOp::ShiftRightAssign,
            value,
        } => {
            if is_i64(ctx, target) && !nonneg_expr(target, facts) {
                push(
                    ctx,
                    out,
                    "E0569",
                    "right shift assignment on signed i64 without a mask or proven non-negative value"
                        .to_owned(),
                    expr.span,
                    "use `target = (target >> shift) & MASK` or prove `target >= 0`",
                );
            }
            check_expr(ctx, value, facts, false, out);
            return;
        }
        _ => {}
    }
    check_children(ctx, expr, facts, masked, out);
}

fn check_children(
    ctx: &Context<'_>,
    expr: &Expr,
    facts: &Facts,
    masked: bool,
    out: &mut Vec<Diagnostic>,
) {
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            check_expr(ctx, left, facts, false, out);
            check_expr(ctx, right, facts, false, out);
        }
        ExprKind::Paren(operand) => check_expr(ctx, operand, facts, masked, out),
        ExprKind::Unary { operand, .. }
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. } => check_expr(ctx, operand, facts, false, out),
        ExprKind::Member { object, .. } => check_expr(ctx, object, facts, false, out),
        ExprKind::Call { callee, args } => {
            check_expr(ctx, callee, facts, false, out);
            for argument in args {
                check_expr(ctx, argument, facts, false, out);
            }
        }
        ExprKind::Index { object, index } => {
            check_expr(ctx, object, facts, false, out);
            check_expr(ctx, index, facts, false, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                check_expr(ctx, element, facts, false, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => check_expr(ctx, element, facts, false, out),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                check_expr(ctx, &field.value, facts, false, out);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            check_expr(ctx, condition, facts, false, out);
            check_block(ctx, then_branch, facts, out);
            if let Some(branch) = else_branch {
                check_expr(ctx, branch, facts, false, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            check_expr(ctx, scrutinee, facts, false, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    check_expr(ctx, guard, facts, false, out);
                }
                check_expr(ctx, &arm.body, facts, false, out);
            }
        }
        ExprKind::Block(block) => check_block(ctx, block, facts, out),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                check_expr(ctx, start, facts, false, out);
            }
            if let Some(end) = end {
                check_expr(ctx, end, facts, false, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            check_expr(ctx, target, facts, false, out);
            check_expr(ctx, value, facts, false, out);
        }
        ExprKind::Return(Some(value)) => check_expr(ctx, value, facts, false, out),
        _ => {}
    }
}

fn check_left_shift(
    ctx: &Context<'_>,
    whole: &Expr,
    left: &Expr,
    right: &Expr,
    facts: &Facts,
    out: &mut Vec<Diagnostic>,
) {
    let Some(name) = identifier(left) else {
        return;
    };
    let Some(amount) = int_literal(right) else {
        if facts.nonneg.contains(name)
            && facts
                .bounded
                .iter()
                .any(|entry| entry.starts_with(&format!("{name}:")))
        {
            return;
        }
        push(
            ctx,
            out,
            "E0570",
            format!("left shift of `{name}` by a dynamic amount has no proven range bound"),
            whole.span,
            "prove `0 <= value && value <= MAX_FOR_BITS` before packing, or use `i64[0..MAX]`",
        );
        return;
    };
    if amount == 0 {
        return;
    }
    if is_i64(ctx, left) && !limit_for(name, facts, Some(amount)) {
        push(
            ctx,
            out,
            "E0570",
            format!("left shift of `{name}` by {amount} has no proven range bound"),
            whole.span,
            "guard `value >= 0 && value <= MAX_FOR_BITS` (or use a ranged `i64[0..MAX]` type) before packing fields with `<<`",
        );
    }
}

fn check_block(ctx: &Context<'_>, block: &Block, facts: &Facts, out: &mut Vec<Diagnostic>) {
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::Let(binding) => {
                if let Some(init) = &binding.init {
                    check_expr(ctx, init, facts, false, out);
                }
            }
            StmtKind::Expr(expr) => check_expr(ctx, expr, facts, false, out),
            StmtKind::ForRange(for_range) => {
                check_expr(ctx, &for_range.start, facts, false, out);
                check_expr(ctx, &for_range.end, facts, false, out);
                check_block(ctx, &for_range.body, facts, out);
            }
            StmtKind::ForC(for_c) => {
                check_stmt(ctx, &for_c.init, facts, out);
                check_expr(ctx, &for_c.condition, facts, false, out);
                check_stmt(ctx, &for_c.step, facts, out);
                check_block(ctx, &for_c.body, facts, out);
            }
            StmtKind::While { condition, body } => {
                check_expr(ctx, condition, facts, false, out);
                check_block(ctx, body, facts, out);
            }
            StmtKind::Loop(body) => check_block(ctx, body, facts, out),
        }
    }
}

fn check_stmt(ctx: &Context<'_>, statement: &Stmt, facts: &Facts, out: &mut Vec<Diagnostic>) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                check_expr(ctx, init, facts, false, out);
            }
        }
        StmtKind::Expr(expr) => check_expr(ctx, expr, facts, false, out),
        _ => {}
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _| {
        let facts = facts_for(function);
        check_block(ctx, &function.body, &facts, out);
    });
}
