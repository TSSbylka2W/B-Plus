use crate::ast::{Block, Expr, ExprKind, Stmt, StmtKind, TypeExpr};

pub fn escapes(statements: &[Stmt], var: &str, action: &str) -> bool {
    statements
        .iter()
        .any(|statement| stmt_escapes(statement, var, action))
        || statements.last().is_some_and(|last| match &last.kind {
            StmtKind::Expr(expr) => expr_returns_var(expr, var),
            _ => false,
        })
}

fn expr_returns_var(expr: &Expr, var: &str) -> bool {
    match &expr.kind {
        ExprKind::Identifier(name) => name == var,
        ExprKind::Paren(inner) => expr_returns_var(inner, var),
        ExprKind::Block(block) => block
            .statements
            .last()
            .is_some_and(|last| match &last.kind {
                StmtKind::Expr(expr) => expr_returns_var(expr, var),
                _ => false,
            }),
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            then_branch
                .statements
                .last()
                .is_some_and(|last| match &last.kind {
                    StmtKind::Expr(expr) => expr_returns_var(expr, var),
                    _ => false,
                })
                || else_branch
                    .as_ref()
                    .is_some_and(|branch| expr_returns_var(branch, var))
        }
        ExprKind::Match { arms, .. } => arms.iter().any(|arm| expr_returns_var(&arm.body, var)),
        _ => false,
    }
}

fn stmt_escapes(statement: &Stmt, var: &str, action: &str) -> bool {
    match &statement.kind {
        StmtKind::Let(let_stmt) => let_stmt
            .init
            .as_ref()
            .is_some_and(|init| is_var(init, var) || expr_escapes(init, var, action, false)),
        StmtKind::Expr(expr) => expr_escapes(expr, var, action, false),
        StmtKind::ForRange(for_range) => {
            expr_escapes(&for_range.start, var, action, false)
                || expr_escapes(&for_range.end, var, action, false)
                || block_escapes(&for_range.body, var, action)
        }
        StmtKind::ForC(for_c) => {
            stmt_escapes(&for_c.init, var, action)
                || expr_escapes(&for_c.condition, var, action, false)
                || stmt_escapes(&for_c.step, var, action)
                || block_escapes(&for_c.body, var, action)
        }
        StmtKind::While { condition, body } => {
            expr_escapes(condition, var, action, false) || block_escapes(body, var, action)
        }
        StmtKind::Loop(body) => block_escapes(body, var, action),
    }
}

fn block_escapes(block: &Block, var: &str, action: &str) -> bool {
    block
        .statements
        .iter()
        .any(|statement| stmt_escapes(statement, var, action))
}

fn is_var(expr: &Expr, var: &str) -> bool {
    match &expr.kind {
        ExprKind::Identifier(name) => name == var,
        ExprKind::Paren(inner) => is_var(inner, var),
        _ => false,
    }
}

fn expr_escapes(expr: &Expr, var: &str, action: &str, returned: bool) -> bool {
    match &expr.kind {
        ExprKind::Identifier(name) => returned && name == var,
        ExprKind::Paren(inner) | ExprKind::Try(inner) => expr_escapes(inner, var, action, returned),
        ExprKind::Call { callee, args } => {
            if let ExprKind::Identifier(name) = &callee.kind {
                let is_var_arg = args.first().is_some_and(|arg| is_var(arg, var));
                if releases_resource(name, action) && is_var_arg {
                    return true;
                }
                if !is_borrowing_builtin(name) && args.iter().any(|arg| is_var(arg, var)) {
                    return true;
                }
            }
            args.iter()
                .any(|arg| expr_escapes(arg, var, action, returned))
                || expr_escapes(callee, var, action, false)
        }
        ExprKind::Return(Some(value)) => expr_escapes(value, var, action, true),
        ExprKind::Block(block) => block_escapes(block, var, action),
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            expr_escapes(condition, var, action, returned)
                || block_escapes(then_branch, var, action)
                || else_branch
                    .as_ref()
                    .is_some_and(|branch| expr_escapes(branch, var, action, returned))
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_escapes(scrutinee, var, action, returned)
                || arms.iter().any(|arm| {
                    arm.guard
                        .as_ref()
                        .is_some_and(|guard| expr_escapes(guard, var, action, returned))
                        || expr_escapes(&arm.body, var, action, returned)
                })
        }
        ExprKind::Binary { left, right, .. } => {
            expr_escapes(left, var, action, returned) || expr_escapes(right, var, action, returned)
        }
        ExprKind::Unary { operand, .. } => expr_escapes(operand, var, action, returned),
        ExprKind::Member { object, .. } => expr_escapes(object, var, action, returned),
        ExprKind::Index { object, index } => {
            expr_escapes(object, var, action, returned)
                || expr_escapes(index, var, action, returned)
        }
        ExprKind::Array(elements) => elements
            .iter()
            .any(|element| expr_escapes(element, var, action, returned)),
        ExprKind::ArrayRepeat { element, .. } => expr_escapes(element, var, action, returned),
        ExprKind::StructLiteral { fields, .. } => fields
            .iter()
            .any(|field| expr_escapes(&field.value, var, action, returned)),
        ExprKind::Range { start, end, .. } => {
            start
                .as_ref()
                .is_some_and(|value| expr_escapes(value, var, action, returned))
                || end
                    .as_ref()
                    .is_some_and(|value| expr_escapes(value, var, action, returned))
        }
        ExprKind::Assign { target, value, .. } => {
            is_var(value, var)
                || expr_escapes(target, var, action, returned)
                || expr_escapes(value, var, action, returned)
        }
        ExprKind::Cast { operand, target } => {
            let escaping = matches!(target, TypeExpr::Pointer(_))
                || matches!(target, TypeExpr::Named(name) if name == "string");
            expr_escapes(operand, var, action, returned || escaping)
        }
        _ => false,
    }
}

fn releases_resource(name: &str, action: &str) -> bool {
    name == action || (action == "mem_free" && name == "mem_free_secret")
}

fn is_borrowing_builtin(name: &str) -> bool {
    (name.starts_with("file_")
        || name.starts_with("net_")
        || name.starts_with("mem_")
        || name.starts_with("thread_")
        || name.starts_with("io_uring_")
        || name.starts_with("print")
        || name.starts_with("str")
        || name.starts_with("abs_"))
        || matches!(
            name,
            "read_file"
                | "write_file"
                | "append_file"
                | "mmap_open"
                | "mmap_close"
                | "i64_to_string"
        )
}
