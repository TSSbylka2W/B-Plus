use super::hygiene_div_consts::collect_consts_block;
use super::hygiene_div_guard::{
    block_terminates, expr_terminates, guards_for, report, safe_denominator,
};
use super::{Context, each_function};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{
    AssignOp, BinaryOp, Block, Expr, ExprKind, ItemKind, LetKeyword, Stmt, StmtKind,
};
use std::collections::BTreeSet;

fn scan_expr(
    ctx: &Context<'_>,
    expr: &Expr,
    safe: &BTreeSet<String>,
    constants: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    match &expr.kind {
        ExprKind::Binary { op, left, right } => {
            if matches!(op, BinaryOp::Divide | BinaryOp::Remainder)
                && !safe_denominator(right, safe, constants)
            {
                report(ctx, right, out);
            }
            scan_expr(ctx, left, safe, constants, out);
            scan_expr(ctx, right, safe, constants, out);
        }
        ExprKind::Assign { target, op, value } => {
            if matches!(op, AssignOp::DivideAssign | AssignOp::RemainderAssign)
                && !safe_denominator(value, safe, constants)
            {
                report(ctx, value, out);
            }
            scan_expr(ctx, target, safe, constants, out);
            scan_expr(ctx, value, safe, constants, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        }
        | ExprKind::ArrayRepeat {
            element: operand, ..
        }
        | ExprKind::Return(Some(operand)) => scan_expr(ctx, operand, safe, constants, out),
        ExprKind::Call { callee, args } => {
            scan_expr(ctx, callee, safe, constants, out);
            for argument in args {
                scan_expr(ctx, argument, safe, constants, out);
            }
        }
        ExprKind::Index { object, index } => {
            scan_expr(ctx, object, safe, constants, out);
            scan_expr(ctx, index, safe, constants, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr(ctx, element, safe, constants, out);
            }
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(ctx, &field.value, safe, constants, out);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            let mut inner = safe.clone();
            handle_if(
                ctx,
                condition,
                then_branch,
                else_branch.as_deref(),
                &mut inner,
                constants,
                out,
            );
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(ctx, scrutinee, safe, constants, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr(ctx, guard, safe, constants, out);
                }
                scan_expr(ctx, &arm.body, safe, constants, out);
            }
        }
        ExprKind::Block(block) => {
            let mut inner = safe.clone();
            scan_block(ctx, block, &mut inner, constants, out);
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(ctx, start, safe, constants, out);
            }
            if let Some(end) = end {
                scan_expr(ctx, end, safe, constants, out);
            }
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

fn handle_if(
    ctx: &Context<'_>,
    condition: &Expr,
    then_branch: &Block,
    else_branch: Option<&Expr>,
    safe: &mut BTreeSet<String>,
    constants: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    scan_expr(ctx, condition, safe, constants, out);
    let true_guards = guards_for(condition, true);
    let false_guards = guards_for(condition, false);
    let mut then_safe = safe.clone();
    then_safe.extend(true_guards.iter().cloned());
    scan_block(ctx, then_branch, &mut then_safe, constants, out);
    let mut else_safe = safe.clone();
    else_safe.extend(false_guards.iter().cloned());
    if let Some(branch) = else_branch {
        scan_expr(ctx, branch, &else_safe, constants, out);
    }
    if block_terminates(then_branch) {
        safe.extend(false_guards);
    }
    if else_branch.is_some_and(expr_terminates) {
        safe.extend(true_guards);
    }
}

fn scan_assert_call(
    ctx: &Context<'_>,
    expr: &Expr,
    safe: &mut BTreeSet<String>,
    constants: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    if let ExprKind::Call { callee, args } = &expr.kind
        && matches!(&callee.kind, ExprKind::Identifier(name) if name == "assert")
        && let Some(condition) = args.first()
    {
        scan_expr(ctx, condition, safe, constants, out);
        safe.extend(guards_for(condition, true));
    }
}

fn scan_stmt(
    ctx: &Context<'_>,
    statement: &Stmt,
    safe: &mut BTreeSet<String>,
    constants: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                scan_expr(ctx, init, safe, constants, out);
            }
        }
        StmtKind::Expr(expr) => {
            if let ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } = &expr.kind
            {
                handle_if(
                    ctx,
                    condition,
                    then_branch,
                    else_branch.as_deref(),
                    safe,
                    constants,
                    out,
                );
            } else {
                scan_expr(ctx, expr, safe, constants, out);
                scan_assert_call(ctx, expr, safe, constants, out);
            }
        }
        StmtKind::ForRange(range) => {
            scan_expr(ctx, &range.start, safe, constants, out);
            scan_expr(ctx, &range.end, safe, constants, out);
            let mut inner = safe.clone();
            scan_block(ctx, &range.body, &mut inner, constants, out);
        }
        StmtKind::ForC(loop_stmt) => {
            let mut inner = safe.clone();
            scan_stmt(ctx, &loop_stmt.init, &mut inner, constants, out);
            scan_expr(ctx, &loop_stmt.condition, &inner, constants, out);
            scan_stmt(ctx, &loop_stmt.step, &mut inner, constants, out);
            scan_block(ctx, &loop_stmt.body, &mut inner, constants, out);
        }
        StmtKind::While { condition, body } => {
            scan_expr(ctx, condition, safe, constants, out);
            let mut inner = safe.clone();
            inner.extend(guards_for(condition, true));
            scan_block(ctx, body, &mut inner, constants, out);
        }
        StmtKind::Loop(body) => {
            let mut inner = safe.clone();
            scan_block(ctx, body, &mut inner, constants, out);
        }
    }
}

fn scan_block(
    ctx: &Context<'_>,
    block: &Block,
    safe: &mut BTreeSet<String>,
    constants: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, safe, constants, out);
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let mut module_constants = BTreeSet::new();
    for item in ctx.program.items() {
        if let ItemKind::Global(Stmt {
            kind: StmtKind::Let(binding),
            ..
        }) = &item.kind
            && binding.keyword == LetKeyword::Const
        {
            module_constants.insert(binding.name.clone());
        }
    }
    each_function(ctx.program, &mut |function, _span| {
        let mut constants = module_constants.clone();
        collect_consts_block(&function.body, &mut constants);
        let mut safe = BTreeSet::new();
        scan_block(ctx, &function.body, &mut safe, &constants, out);
    });
}
