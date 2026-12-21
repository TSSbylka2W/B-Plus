use crate::ast::{Expr, ExprKind, Stmt, StmtKind};

pub fn manage_nested_stmt(statement: &mut Stmt, counter: &mut usize) {
    match &mut statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &mut let_stmt.init {
                manage_nested_expr(init, counter);
            }
        }
        StmtKind::Expr(expr) => manage_nested_expr(expr, counter),
        StmtKind::ForRange(for_range) => {
            manage_nested_expr(&mut for_range.start, counter);
            manage_nested_expr(&mut for_range.end, counter);
            super::raii::manage_block(&mut for_range.body, counter);
        }
        StmtKind::ForC(for_c) => {
            manage_nested_stmt(&mut for_c.init, counter);
            manage_nested_expr(&mut for_c.condition, counter);
            manage_nested_stmt(&mut for_c.step, counter);
            super::raii::manage_block(&mut for_c.body, counter);
        }
        StmtKind::While { condition, body } => {
            manage_nested_expr(condition, counter);
            super::raii::manage_block(body, counter);
        }
        StmtKind::Loop(body) => super::raii::manage_block(body, counter),
    }
}

fn manage_nested_expr(expr: &mut Expr, counter: &mut usize) {
    match &mut expr.kind {
        ExprKind::Binary { left, right, .. } => {
            manage_nested_expr(left, counter);
            manage_nested_expr(right, counter);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => {
            manage_nested_expr(operand, counter);
        }
        ExprKind::Call { callee, args } => {
            manage_nested_expr(callee, counter);
            for arg in args {
                manage_nested_expr(arg, counter);
            }
        }
        ExprKind::Index { object, index } => {
            manage_nested_expr(object, counter);
            manage_nested_expr(index, counter);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                manage_nested_expr(element, counter);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => {
            manage_nested_expr(element, counter);
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                manage_nested_expr(&mut field.value, counter);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            manage_nested_expr(condition, counter);
            super::raii::manage_block(then_branch, counter);
            if let Some(branch) = else_branch {
                manage_nested_expr(branch, counter);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            manage_nested_expr(scrutinee, counter);
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    manage_nested_expr(guard, counter);
                }
                manage_nested_expr(&mut arm.body, counter);
            }
        }
        ExprKind::Block(block) => super::raii::manage_block(block, counter),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                manage_nested_expr(start, counter);
            }
            if let Some(end) = end {
                manage_nested_expr(end, counter);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            manage_nested_expr(target, counter);
            manage_nested_expr(value, counter);
        }
        ExprKind::Return(Some(value)) => manage_nested_expr(value, counter),
        ExprKind::Try(inner) | ExprKind::Paren(inner) => manage_nested_expr(inner, counter),
        ExprKind::Cast { operand, .. } => manage_nested_expr(operand, counter),
        _ => {}
    }
}
