use super::raii::{Cleanup, cleanup_statements, gen_span};
use crate::ast::{Block, Expr, ExprKind, Stmt, StmtKind};

fn rewrite_loop_block(block: &mut Block, cleanups: &[Cleanup], counter: &mut usize) {
    for statement in &mut block.statements {
        rewrite_stmt(statement, cleanups, counter, false);
    }
}

pub fn rewrite_stmt(
    statement: &mut Stmt,
    cleanups: &[Cleanup],
    counter: &mut usize,
    wrap_break: bool,
) {
    match &mut statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &mut let_stmt.init {
                rewrite_expr(init, cleanups, counter, wrap_break);
            }
        }
        StmtKind::Expr(expr) => rewrite_expr(expr, cleanups, counter, wrap_break),
        StmtKind::ForRange(for_range) => {
            rewrite_expr(&mut for_range.start, cleanups, counter, wrap_break);
            rewrite_expr(&mut for_range.end, cleanups, counter, wrap_break);
            rewrite_loop_block(&mut for_range.body, cleanups, counter);
        }
        StmtKind::ForC(for_c) => {
            rewrite_stmt(&mut for_c.init, cleanups, counter, wrap_break);
            rewrite_expr(&mut for_c.condition, cleanups, counter, false);
            rewrite_stmt(&mut for_c.step, cleanups, counter, false);
            rewrite_loop_block(&mut for_c.body, cleanups, counter);
        }
        StmtKind::While { condition, body } => {
            rewrite_expr(condition, cleanups, counter, wrap_break);
            rewrite_loop_block(body, cleanups, counter);
        }
        StmtKind::Loop(body) => rewrite_loop_block(body, cleanups, counter),
    }
}

fn wrap_exit(expr: Expr, cleanups: &[Cleanup], counter: &mut usize) -> Expr {
    let mut statements = Vec::new();
    for cleanup in cleanups {
        statements.extend(cleanup_statements(cleanup, counter));
    }
    let statement_span = gen_span(counter);
    statements.push(Stmt::new(StmtKind::Expr(expr), statement_span));
    let block_span = gen_span(counter);
    let block_expr_span = gen_span(counter);
    Expr::new(
        ExprKind::Block(Block {
            statements,
            span: block_span,
        }),
        block_expr_span,
    )
}

fn rewrite_expr(expr: &mut Expr, cleanups: &[Cleanup], counter: &mut usize, wrap_break: bool) {
    let span = expr.span;
    match &mut expr.kind {
        ExprKind::Return(value) => {
            if let Some(value) = value {
                rewrite_expr(value, cleanups, counter, wrap_break);
            }
            let original = Expr::new(expr.kind.clone(), span);
            *expr = wrap_exit(original, cleanups, counter);
        }
        ExprKind::Break | ExprKind::Continue => {
            if wrap_break && !cleanups.is_empty() {
                let original = Expr::new(expr.kind.clone(), span);
                *expr = wrap_exit(original, cleanups, counter);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            rewrite_expr(left, cleanups, counter, wrap_break);
            rewrite_expr(right, cleanups, counter, wrap_break);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => {
            rewrite_expr(operand, cleanups, counter, wrap_break);
        }
        ExprKind::Call { callee, args } => {
            rewrite_expr(callee, cleanups, counter, wrap_break);
            for arg in args {
                rewrite_expr(arg, cleanups, counter, wrap_break);
            }
        }
        ExprKind::Index { object, index } => {
            rewrite_expr(object, cleanups, counter, wrap_break);
            rewrite_expr(index, cleanups, counter, wrap_break);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                rewrite_expr(element, cleanups, counter, wrap_break);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => {
            rewrite_expr(element, cleanups, counter, wrap_break);
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                rewrite_expr(&mut field.value, cleanups, counter, wrap_break);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            rewrite_expr(condition, cleanups, counter, wrap_break);
            for statement in &mut then_branch.statements {
                rewrite_stmt(statement, cleanups, counter, wrap_break);
            }
            if let Some(branch) = else_branch {
                rewrite_expr(branch, cleanups, counter, wrap_break);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            rewrite_expr(scrutinee, cleanups, counter, wrap_break);
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    rewrite_expr(guard, cleanups, counter, wrap_break);
                }
                rewrite_expr(&mut arm.body, cleanups, counter, wrap_break);
            }
        }
        ExprKind::Block(block) => {
            for statement in &mut block.statements {
                rewrite_stmt(statement, cleanups, counter, wrap_break);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                rewrite_expr(start, cleanups, counter, wrap_break);
            }
            if let Some(end) = end {
                rewrite_expr(end, cleanups, counter, wrap_break);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            rewrite_expr(target, cleanups, counter, wrap_break);
            rewrite_expr(value, cleanups, counter, wrap_break);
        }
        ExprKind::Try(inner) | ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => {
            rewrite_expr(inner, cleanups, counter, wrap_break);
        }
        _ => {}
    }
}
