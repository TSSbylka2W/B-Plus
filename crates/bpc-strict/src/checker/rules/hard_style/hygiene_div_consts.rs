use bpc_parser::ast::{Block, Expr, ExprKind, LetKeyword, Stmt, StmtKind};
use std::collections::BTreeSet;

fn collect_consts_expr(expr: &Expr, constants: &mut BTreeSet<String>) {
    match &expr.kind {
        ExprKind::Literal(_)
        | ExprKind::Identifier(_)
        | ExprKind::Return(None)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Type(_))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Type(_)) => {}
        ExprKind::Binary { left, right, .. } => {
            collect_consts_expr(left, constants);
            collect_consts_expr(right, constants);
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
        | ExprKind::Return(Some(operand)) => collect_consts_expr(operand, constants),
        ExprKind::Call { callee, args } => {
            collect_consts_expr(callee, constants);
            for argument in args {
                collect_consts_expr(argument, constants);
            }
        }
        ExprKind::Index { object, index } => {
            collect_consts_expr(object, constants);
            collect_consts_expr(index, constants);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                collect_consts_expr(element, constants);
            }
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                collect_consts_expr(&field.value, constants);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_consts_expr(condition, constants);
            collect_consts_block(then_branch, constants);
            if let Some(branch) = else_branch {
                collect_consts_expr(branch, constants);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_consts_expr(scrutinee, constants);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    collect_consts_expr(guard, constants);
                }
                collect_consts_expr(&arm.body, constants);
            }
        }
        ExprKind::Block(block) => collect_consts_block(block, constants),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_consts_expr(start, constants);
            }
            if let Some(end) = end {
                collect_consts_expr(end, constants);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            collect_consts_expr(target, constants);
            collect_consts_expr(value, constants);
        }
        ExprKind::Sizeof(bpc_parser::ast::SizeofOperand::Expr(inner))
        | ExprKind::Alignof(bpc_parser::ast::SizeofOperand::Expr(inner)) => {
            collect_consts_expr(inner, constants);
        }
    }
}

fn collect_consts_stmt(statement: &Stmt, constants: &mut BTreeSet<String>) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if binding.keyword == LetKeyword::Const {
                constants.insert(binding.name.clone());
            }
            if let Some(init) = &binding.init {
                collect_consts_expr(init, constants);
            }
        }
        StmtKind::Expr(expr) => collect_consts_expr(expr, constants),
        StmtKind::ForRange(range) => {
            collect_consts_expr(&range.start, constants);
            collect_consts_expr(&range.end, constants);
            collect_consts_block(&range.body, constants);
        }
        StmtKind::ForC(loop_stmt) => {
            collect_consts_stmt(&loop_stmt.init, constants);
            collect_consts_expr(&loop_stmt.condition, constants);
            collect_consts_stmt(&loop_stmt.step, constants);
            collect_consts_block(&loop_stmt.body, constants);
        }
        StmtKind::While { condition, body } => {
            collect_consts_expr(condition, constants);
            collect_consts_block(body, constants);
        }
        StmtKind::Loop(body) => collect_consts_block(body, constants),
    }
}

pub(super) fn collect_consts_block(block: &Block, constants: &mut BTreeSet<String>) {
    for statement in &block.statements {
        collect_consts_stmt(statement, constants);
    }
}
