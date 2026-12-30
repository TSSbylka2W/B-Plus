use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, Stmt, StmtKind};

const MAX_FUNCTION_LINES: usize = 50;

fn expr_lines(expr: &Expr) -> usize {
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            expr_lines(condition)
                + block_lines(then_branch)
                + else_branch.as_ref().map_or(0, |branch| expr_lines(branch))
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_lines(scrutinee)
                + arms
                    .iter()
                    .map(|arm| arm.guard.as_ref().map_or(0, expr_lines) + expr_lines(&arm.body))
                    .sum::<usize>()
        }
        ExprKind::Block(block) => block_lines(block),
        ExprKind::Binary { left, right, .. } => expr_lines(left) + expr_lines(right),
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => expr_lines(operand),
        ExprKind::Call { callee, args } => {
            expr_lines(callee) + args.iter().map(expr_lines).sum::<usize>()
        }
        ExprKind::Index { object, index } => expr_lines(object) + expr_lines(index),
        ExprKind::Array(elements) => elements.iter().map(expr_lines).sum(),
        ExprKind::ArrayRepeat { element, .. } => expr_lines(element),
        ExprKind::StructLiteral { fields, .. } => {
            fields.iter().map(|field| expr_lines(&field.value)).sum()
        }
        ExprKind::Range { start, end, .. } => {
            start.as_ref().map_or(0, |value| expr_lines(value))
                + end.as_ref().map_or(0, |value| expr_lines(value))
        }
        ExprKind::Assign { target, value, .. } => expr_lines(target) + expr_lines(value),
        ExprKind::Return(Some(value)) => expr_lines(value),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => expr_lines(inner),
        ExprKind::Literal(_)
        | ExprKind::Identifier(_)
        | ExprKind::Return(None)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Sizeof(_)
        | ExprKind::Alignof(_) => 0,
    }
}

fn stmt_lines(statement: &Stmt) -> usize {
    let nested = match &statement.kind {
        StmtKind::Let(binding) => binding.init.as_ref().map_or(0, expr_lines),
        StmtKind::Expr(expr) => expr_lines(expr),
        StmtKind::ForRange(range) => {
            expr_lines(&range.start) + expr_lines(&range.end) + block_lines(&range.body)
        }
        StmtKind::ForC(loop_stmt) => {
            stmt_lines(&loop_stmt.init)
                + expr_lines(&loop_stmt.condition)
                + stmt_lines(&loop_stmt.step)
                + block_lines(&loop_stmt.body)
        }
        StmtKind::While { condition, body } => expr_lines(condition) + block_lines(body),
        StmtKind::Loop(body) => block_lines(body),
    };
    1 + nested
}

fn block_lines(block: &Block) -> usize {
    block.statements.iter().map(stmt_lines).sum()
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, span| {
        let lines = block_lines(&function.body);
        if lines <= MAX_FUNCTION_LINES {
            return;
        }
        push(
            ctx,
            out,
            "E0544",
            format!(
                "function `{}` body has {lines} statement lines (limit {MAX_FUNCTION_LINES})",
                function.name
            ),
            span,
            "extract cohesive pure helper functions or a config struct so one function stays at most 50 body lines",
        );
    });
}
