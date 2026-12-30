use bpc_parser::ast::{Block, Expr, ExprKind, Stmt, StmtKind};

fn count_expr(expr: &Expr, name: &str) -> usize {
    let mut total = 0;
    if matches!(&expr.kind, ExprKind::Identifier(identifier) if identifier == name) {
        total += 1;
    }
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            total += count_expr(left, name) + count_expr(right, name);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => total += count_expr(operand, name),
        ExprKind::Index { object, index } => {
            total += count_expr(object, name) + count_expr(index, name);
        }
        ExprKind::Call { callee, args } => {
            total += count_expr(callee, name);
            for argument in args {
                total += count_expr(argument, name);
            }
        }
        ExprKind::Array(elements) => {
            for element in elements {
                total += count_expr(element, name);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => total += count_expr(element, name),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                total += count_expr(&field.value, name);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            total += count_expr(condition, name) + count_block(then_branch, name);
            if let Some(branch) = else_branch {
                total += count_expr(branch, name);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            total += count_expr(scrutinee, name);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    total += count_expr(guard, name);
                }
                total += count_expr(&arm.body, name);
            }
        }
        ExprKind::Block(block) => total += count_block(block, name),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                total += count_expr(start, name);
            }
            if let Some(end) = end {
                total += count_expr(end, name);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            total += count_expr(target, name) + count_expr(value, name);
        }
        ExprKind::Return(Some(value)) => total += count_expr(value, name),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            total += count_expr(inner, name);
        }
        ExprKind::Literal(_)
        | ExprKind::Identifier(_)
        | ExprKind::Return(None)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Sizeof(_)
        | ExprKind::Alignof(_) => {}
    }
    total
}

fn count_stmt(statement: &Stmt, name: &str) -> usize {
    match &statement.kind {
        StmtKind::Let(binding) => binding
            .init
            .as_ref()
            .map_or(0, |init| count_expr(init, name)),
        StmtKind::Expr(expr) => count_expr(expr, name),
        StmtKind::ForRange(range) => {
            count_expr(&range.start, name)
                + count_expr(&range.end, name)
                + count_block(&range.body, name)
        }
        StmtKind::ForC(loop_stmt) => {
            count_stmt(&loop_stmt.init, name)
                + count_expr(&loop_stmt.condition, name)
                + count_stmt(&loop_stmt.step, name)
                + count_block(&loop_stmt.body, name)
        }
        StmtKind::While { condition, body } => {
            count_expr(condition, name) + count_block(body, name)
        }
        StmtKind::Loop(body) => count_block(body, name),
    }
}

pub(super) fn count_block(block: &Block, name: &str) -> usize {
    block
        .statements
        .iter()
        .map(|statement| count_stmt(statement, name))
        .sum()
}
