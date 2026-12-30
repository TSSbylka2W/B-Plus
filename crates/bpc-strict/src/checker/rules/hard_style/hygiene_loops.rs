use super::hygiene_loops_consts::collect_consts_block;
use super::hygiene_loops_mutation::{bounded_condition, collect_mutated_block};
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, ItemKind, LetKeyword, Stmt, StmtKind};
use std::collections::BTreeSet;

fn scan_expr(
    ctx: &Context<'_>,
    expr: &Expr,
    depth: usize,
    allow_nested: bool,
    constants: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr(ctx, condition, depth, allow_nested, constants, out);
            scan_block(ctx, then_branch, depth, allow_nested, constants, out);
            if let Some(branch) = else_branch {
                scan_expr(ctx, branch, depth, allow_nested, constants, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr(ctx, scrutinee, depth, allow_nested, constants, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr(ctx, guard, depth, allow_nested, constants, out);
                }
                scan_expr(ctx, &arm.body, depth, allow_nested, constants, out);
            }
        }
        ExprKind::Block(block) => scan_block(ctx, block, depth, allow_nested, constants, out),
        ExprKind::Binary { left, right, .. } => {
            scan_expr(ctx, left, depth, allow_nested, constants, out);
            scan_expr(ctx, right, depth, allow_nested, constants, out);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => scan_expr(ctx, operand, depth, allow_nested, constants, out),
        ExprKind::Call { callee, args } => {
            scan_expr(ctx, callee, depth, allow_nested, constants, out);
            for argument in args {
                scan_expr(ctx, argument, depth, allow_nested, constants, out);
            }
        }
        ExprKind::Index { object, index } => {
            scan_expr(ctx, object, depth, allow_nested, constants, out);
            scan_expr(ctx, index, depth, allow_nested, constants, out);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr(ctx, element, depth, allow_nested, constants, out);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => {
            scan_expr(ctx, element, depth, allow_nested, constants, out);
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr(ctx, &field.value, depth, allow_nested, constants, out);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr(ctx, start, depth, allow_nested, constants, out);
            }
            if let Some(end) = end {
                scan_expr(ctx, end, depth, allow_nested, constants, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr(ctx, target, depth, allow_nested, constants, out);
            scan_expr(ctx, value, depth, allow_nested, constants, out);
        }
        ExprKind::Return(Some(value)) => {
            scan_expr(ctx, value, depth, allow_nested, constants, out);
        }
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            scan_expr(ctx, inner, depth, allow_nested, constants, out);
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

fn report_nested(
    ctx: &Context<'_>,
    out: &mut Vec<Diagnostic>,
    depth: usize,
    allow_nested: bool,
    span: bpc_diagnostics::ByteSpan,
) {
    if depth > 0 && !allow_nested {
        push(
            ctx,
            out,
            "E0551",
            "nested loop creates accidental quadratic work".to_owned(),
            span,
            "extract one loop into a helper or mark a deliberate fixed-size kernel with #[matrix_kernel]",
        );
    }
}

fn scan_stmt(
    ctx: &Context<'_>,
    statement: &Stmt,
    depth: usize,
    allow_nested: bool,
    constants: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                scan_expr(ctx, init, depth, allow_nested, constants, out);
            }
        }
        StmtKind::Expr(expr) => scan_expr(ctx, expr, depth, allow_nested, constants, out),
        StmtKind::ForRange(range) => {
            report_nested(ctx, out, depth, allow_nested, statement.span);
            scan_expr(ctx, &range.start, depth, allow_nested, constants, out);
            scan_expr(ctx, &range.end, depth, allow_nested, constants, out);
            scan_block(ctx, &range.body, depth + 1, allow_nested, constants, out);
        }
        StmtKind::ForC(loop_stmt) => {
            report_nested(ctx, out, depth, allow_nested, statement.span);
            scan_stmt(
                ctx,
                &loop_stmt.init,
                depth + 1,
                allow_nested,
                constants,
                out,
            );
            scan_expr(
                ctx,
                &loop_stmt.condition,
                depth + 1,
                allow_nested,
                constants,
                out,
            );
            scan_stmt(
                ctx,
                &loop_stmt.step,
                depth + 1,
                allow_nested,
                constants,
                out,
            );
            scan_block(
                ctx,
                &loop_stmt.body,
                depth + 1,
                allow_nested,
                constants,
                out,
            );
        }
        StmtKind::While { condition, body } => {
            let mut mutated = BTreeSet::new();
            collect_mutated_block(body, &mut mutated);
            if !bounded_condition(condition, &mutated, constants) {
                push(
                    ctx,
                    out,
                    "E0545",
                    "unbounded while loop has no explicit fuse counter against a named constant"
                        .to_owned(),
                    statement.span,
                    "add a monotonic fuse counter guarded by `steps < MAX_..._STEPS` and increment it in the loop body",
                );
            }
            report_nested(ctx, out, depth, allow_nested, statement.span);
            scan_expr(ctx, condition, depth, allow_nested, constants, out);
            scan_block(ctx, body, depth + 1, allow_nested, constants, out);
        }
        StmtKind::Loop(body) => {
            push(
                ctx,
                out,
                "E0545",
                "infinite `loop` without an explicit fuse counter is forbidden".to_owned(),
                statement.span,
                "replace `loop` with `for step in 0..MAX_..._STEPS` or a guarded while with a named fuse constant",
            );
            report_nested(ctx, out, depth, allow_nested, statement.span);
            scan_block(ctx, body, depth + 1, allow_nested, constants, out);
        }
    }
}

fn scan_block(
    ctx: &Context<'_>,
    block: &Block,
    depth: usize,
    allow_nested: bool,
    constants: &BTreeSet<String>,
    out: &mut Vec<Diagnostic>,
) {
    for statement in &block.statements {
        scan_stmt(ctx, statement, depth, allow_nested, constants, out);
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
        let allow_nested = function
            .attributes
            .iter()
            .any(|attribute| attribute.name == "matrix_kernel");
        let mut constants = module_constants.clone();
        collect_consts_block(&function.body, &mut constants);
        scan_block(ctx, &function.body, 0, allow_nested, &constants, out);
    });
}
