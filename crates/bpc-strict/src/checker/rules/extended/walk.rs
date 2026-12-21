use bpc_parser::ast::{Block, Expr, ExprKind, Pattern, Stmt, StmtKind};

pub fn visit_expr(expr: &Expr, visit: &mut impl FnMut(&Expr)) {
    visit(expr);
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            visit_expr(left, visit);
            visit_expr(right, visit);
        }
        ExprKind::Unary { operand, .. } => visit_expr(operand, visit),
        ExprKind::Call { callee, args } => {
            visit_expr(callee, visit);
            for arg in args {
                visit_expr(arg, visit);
            }
        }
        ExprKind::Member { object, .. } => visit_expr(object, visit),
        ExprKind::Index { object, index } => {
            visit_expr(object, visit);
            visit_expr(index, visit);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                visit_expr(element, visit);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => visit_expr(element, visit),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                visit_expr(&field.value, visit);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            visit_expr(condition, visit);
            visit_block(then_branch, visit);
            if let Some(branch) = else_branch {
                visit_expr(branch, visit);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            visit_expr(scrutinee, visit);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    visit_expr(guard, visit);
                }
                visit_expr(&arm.body, visit);
            }
        }
        ExprKind::Block(block) => visit_block(block, visit),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                visit_expr(start, visit);
            }
            if let Some(end) = end {
                visit_expr(end, visit);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            visit_expr(target, visit);
            visit_expr(value, visit);
        }
        ExprKind::Return(Some(value)) => visit_expr(value, visit),
        ExprKind::Try(inner) | ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => {
            visit_expr(inner, visit);
        }
        _ => {}
    }
}

pub fn visit_block(block: &Block, visit: &mut impl FnMut(&Expr)) {
    for statement in &block.statements {
        visit_stmt(statement, visit);
    }
}

pub fn visit_stmt(statement: &Stmt, visit: &mut impl FnMut(&Expr)) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &let_stmt.init {
                visit_expr(init, visit);
            }
        }
        StmtKind::Expr(expr) => visit_expr(expr, visit),
        StmtKind::ForRange(for_range) => {
            visit_expr(&for_range.start, visit);
            visit_expr(&for_range.end, visit);
            visit_block(&for_range.body, visit);
        }
        StmtKind::ForC(for_c) => {
            visit_stmt(&for_c.init, visit);
            visit_expr(&for_c.condition, visit);
            visit_stmt(&for_c.step, visit);
            visit_block(&for_c.body, visit);
        }
        StmtKind::While { condition, body } => {
            visit_expr(condition, visit);
            visit_block(body, visit);
        }
        StmtKind::Loop(body) => visit_block(body, visit),
    }
}

pub fn pattern_is_wildcard(pattern: &Pattern) -> bool {
    matches!(pattern, Pattern::Wildcard | Pattern::Identifier(_))
}
