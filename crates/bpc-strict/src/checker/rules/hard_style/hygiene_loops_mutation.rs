use bpc_parser::ast::{BinaryOp, Block, Expr, ExprKind, Literal, Stmt, StmtKind, UnaryOp};
use std::collections::BTreeSet;

fn collect_mutated_expr(expr: &Expr, mutated: &mut BTreeSet<String>) {
    match &expr.kind {
        ExprKind::Assign { target, value, .. } => {
            if let ExprKind::Identifier(name) = &target.kind {
                mutated.insert(name.clone());
            }
            collect_mutated_expr(target, mutated);
            collect_mutated_expr(value, mutated);
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_mutated_expr(condition, mutated);
            collect_mutated_block(then_branch, mutated);
            if let Some(branch) = else_branch {
                collect_mutated_expr(branch, mutated);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_mutated_expr(scrutinee, mutated);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    collect_mutated_expr(guard, mutated);
                }
                collect_mutated_expr(&arm.body, mutated);
            }
        }
        ExprKind::Block(block) => collect_mutated_block(block, mutated),
        ExprKind::Binary { left, right, .. } => {
            collect_mutated_expr(left, mutated);
            collect_mutated_expr(right, mutated);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        } => collect_mutated_expr(operand, mutated),
        ExprKind::Call { callee, args } => {
            collect_mutated_expr(callee, mutated);
            for argument in args {
                collect_mutated_expr(argument, mutated);
            }
        }
        ExprKind::Index { object, index } => {
            collect_mutated_expr(object, mutated);
            collect_mutated_expr(index, mutated);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                collect_mutated_expr(element, mutated);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => collect_mutated_expr(element, mutated),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                collect_mutated_expr(&field.value, mutated);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_mutated_expr(start, mutated);
            }
            if let Some(end) = end {
                collect_mutated_expr(end, mutated);
            }
        }
        ExprKind::Return(Some(value)) => collect_mutated_expr(value, mutated),
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            collect_mutated_expr(inner, mutated);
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

fn collect_mutated_stmt(statement: &Stmt, mutated: &mut BTreeSet<String>) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                collect_mutated_expr(init, mutated);
            }
        }
        StmtKind::Expr(expr) => collect_mutated_expr(expr, mutated),
        StmtKind::ForRange(range) => {
            collect_mutated_expr(&range.start, mutated);
            collect_mutated_expr(&range.end, mutated);
            collect_mutated_block(&range.body, mutated);
        }
        StmtKind::ForC(loop_stmt) => {
            collect_mutated_stmt(&loop_stmt.init, mutated);
            collect_mutated_expr(&loop_stmt.condition, mutated);
            collect_mutated_stmt(&loop_stmt.step, mutated);
            collect_mutated_block(&loop_stmt.body, mutated);
        }
        StmtKind::While { condition, body } => {
            collect_mutated_expr(condition, mutated);
            collect_mutated_block(body, mutated);
        }
        StmtKind::Loop(body) => collect_mutated_block(body, mutated),
    }
}

pub(super) fn collect_mutated_block(block: &Block, mutated: &mut BTreeSet<String>) {
    for statement in &block.statements {
        collect_mutated_stmt(statement, mutated);
    }
}

fn is_constant_bound(expr: &Expr, constants: &BTreeSet<String>) -> bool {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => crate::literal::parse_integer(text).is_some(),
        ExprKind::Identifier(name) => constants.contains(name),
        ExprKind::Sizeof(_) | ExprKind::Alignof(_) => true,
        ExprKind::Paren(inner) => is_constant_bound(inner, constants),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => is_constant_bound(operand, constants),
        _ => false,
    }
}

pub(super) fn bounded_condition(
    expr: &Expr,
    mutated: &BTreeSet<String>,
    constants: &BTreeSet<String>,
) -> bool {
    match &expr.kind {
        ExprKind::Paren(inner) => bounded_condition(inner, mutated, constants),
        ExprKind::Binary {
            op: BinaryOp::LogicalAnd,
            left,
            right,
        } => {
            bounded_condition(left, mutated, constants)
                || bounded_condition(right, mutated, constants)
        }
        ExprKind::Binary {
            op:
                BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::NotEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual,
            left,
            right,
        } => {
            let left_mutated =
                matches!(&left.kind, ExprKind::Identifier(name) if mutated.contains(name));
            let right_mutated =
                matches!(&right.kind, ExprKind::Identifier(name) if mutated.contains(name));
            (left_mutated && is_constant_bound(right, constants))
                || (right_mutated && is_constant_bound(left, constants))
        }
        _ => false,
    }
}
