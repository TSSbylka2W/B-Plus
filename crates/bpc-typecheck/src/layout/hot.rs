use bpc_parser::ast::{Block, Expr, ExprKind, ItemKind, Program, Stmt, StmtKind};
use std::collections::HashMap;

pub(super) fn field_accesses(program: &Program) -> HashMap<String, u64> {
    let mut hot = HashMap::new();
    for item in program.items() {
        if let ItemKind::Function(function) = &item.kind {
            visit_block(&function.body, 0, &mut hot);
        }
    }
    hot
}

fn visit_block(block: &Block, depth: u32, hot: &mut HashMap<String, u64>) {
    for statement in &block.statements {
        visit_stmt(statement, depth, hot);
    }
}

fn visit_stmt(statement: &Stmt, depth: u32, hot: &mut HashMap<String, u64>) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &let_stmt.init {
                visit_expr(init, depth, hot);
            }
        }
        StmtKind::Expr(expr) => visit_expr(expr, depth, hot),
        StmtKind::ForRange(for_stmt) => {
            visit_expr(&for_stmt.start, depth, hot);
            visit_expr(&for_stmt.end, depth, hot);
            visit_block(&for_stmt.body, depth.saturating_add(1), hot);
        }
        StmtKind::ForC(for_stmt) => {
            visit_stmt(&for_stmt.init, depth, hot);
            visit_expr(&for_stmt.condition, depth, hot);
            visit_stmt(&for_stmt.step, depth, hot);
            visit_block(&for_stmt.body, depth.saturating_add(1), hot);
        }
        StmtKind::While { condition, body } => {
            visit_expr(condition, depth, hot);
            visit_block(body, depth.saturating_add(1), hot);
        }
        StmtKind::Loop(body) => visit_block(body, depth.saturating_add(1), hot),
    }
}

fn visit_expr(expr: &Expr, depth: u32, hot: &mut HashMap<String, u64>) {
    match &expr.kind {
        ExprKind::Member { object, name } => {
            if depth > 0 {
                let count = hot.entry(name.clone()).or_insert(0);
                *count = count.saturating_add(1);
            }
            visit_expr(object, depth, hot);
        }
        ExprKind::Binary { left, right, .. } => {
            visit_expr(left, depth, hot);
            visit_expr(right, depth, hot);
        }
        ExprKind::Unary { operand, .. } | ExprKind::Cast { operand, .. } => {
            visit_expr(operand, depth, hot);
        }
        ExprKind::Call { callee, args } => {
            visit_expr(callee, depth, hot);
            for arg in args {
                visit_expr(arg, depth, hot);
            }
        }
        ExprKind::Index { object, index } => {
            visit_expr(object, depth, hot);
            visit_expr(index, depth, hot);
        }
        ExprKind::Array(items) => {
            for item in items {
                visit_expr(item, depth, hot);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => visit_expr(element, depth, hot),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                if depth > 0 {
                    let count = hot.entry(field.name.clone()).or_insert(0);
                    *count = count.saturating_add(1);
                }
                visit_expr(&field.value, depth, hot);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            visit_expr(condition, depth, hot);
            visit_block(then_branch, depth, hot);
            if let Some(branch) = else_branch {
                visit_expr(branch, depth, hot);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            visit_expr(scrutinee, depth, hot);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    visit_expr(guard, depth, hot);
                }
                visit_expr(&arm.body, depth, hot);
            }
        }
        ExprKind::Block(block) => visit_block(block, depth, hot),
        ExprKind::Assign { target, value, .. } => {
            visit_expr(target, depth, hot);
            visit_expr(value, depth, hot);
        }
        ExprKind::Return(value) => {
            if let Some(value) = value {
                visit_expr(value, depth, hot);
            }
        }
        ExprKind::Try(value) | ExprKind::Paren(value) => visit_expr(value, depth, hot),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                visit_expr(start, depth, hot);
            }
            if let Some(end) = end {
                visit_expr(end, depth, hot);
            }
        }
        ExprKind::Literal(_)
        | ExprKind::Identifier(_)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Sizeof(_)
        | ExprKind::Alignof(_) => {}
    }
}
