use super::Rules;
use bpc_parser::ast::{Block, Expr, ExprKind, Stmt, StmtKind};
use bpc_resolver::{DefId, DefKind};
use std::collections::BTreeSet;

pub(super) fn collect_block_calls(block: &Block, rules: &Rules<'_>, out: &mut BTreeSet<DefId>) {
    for statement in &block.statements {
        collect_stmt_calls(statement, rules, out);
    }
}

fn collect_stmt_calls(statement: &Stmt, rules: &Rules<'_>, out: &mut BTreeSet<DefId>) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &let_stmt.init {
                collect_expr_calls(init, rules, out);
            }
        }
        StmtKind::Expr(expr) => collect_expr_calls(expr, rules, out),
        StmtKind::ForRange(for_range) => {
            collect_expr_calls(&for_range.start, rules, out);
            collect_expr_calls(&for_range.end, rules, out);
            collect_block_calls(&for_range.body, rules, out);
        }
        StmtKind::ForC(for_c) => {
            collect_stmt_calls(&for_c.init, rules, out);
            collect_expr_calls(&for_c.condition, rules, out);
            collect_stmt_calls(&for_c.step, rules, out);
            collect_block_calls(&for_c.body, rules, out);
        }
        StmtKind::While { condition, body } => {
            collect_expr_calls(condition, rules, out);
            collect_block_calls(body, rules, out);
        }
        StmtKind::Loop(body) => collect_block_calls(body, rules, out),
    }
}

fn collect_call_args(args: &[Expr], rules: &Rules<'_>, out: &mut BTreeSet<DefId>) {
    for arg in args {
        collect_expr_calls(arg, rules, out);
    }
}

fn collect_expr_calls(expr: &Expr, rules: &Rules<'_>, out: &mut BTreeSet<DefId>) {
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            collect_expr_calls(left, rules, out);
            collect_expr_calls(right, rules, out);
        }
        ExprKind::Unary { operand, .. } => collect_expr_calls(operand, rules, out),
        ExprKind::Call { callee, args } => {
            if let Some(id) = rules.index.ref_at(callee.span)
                && rules.def_kind(id) == Some(DefKind::Function)
            {
                out.insert(id);
            }
            collect_expr_calls(callee, rules, out);
            collect_call_args(args, rules, out);
        }
        ExprKind::Member { object, .. } => collect_expr_calls(object, rules, out),
        ExprKind::Index { object, index } => {
            collect_expr_calls(object, rules, out);
            collect_expr_calls(index, rules, out);
        }
        ExprKind::Array(elements) => collect_call_args(elements, rules, out),
        ExprKind::ArrayRepeat { element, .. } => {
            collect_expr_calls(element, rules, out);
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                collect_expr_calls(&field.value, rules, out);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_expr_calls(condition, rules, out);
            collect_block_calls(then_branch, rules, out);
            if let Some(branch) = else_branch {
                collect_expr_calls(branch, rules, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_expr_calls(scrutinee, rules, out);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    collect_expr_calls(guard, rules, out);
                }
                collect_expr_calls(&arm.body, rules, out);
            }
        }
        ExprKind::Block(block) => collect_block_calls(block, rules, out),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_expr_calls(start, rules, out);
            }
            if let Some(end) = end {
                collect_expr_calls(end, rules, out);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            collect_expr_calls(target, rules, out);
            collect_expr_calls(value, rules, out);
        }
        ExprKind::Return(Some(value)) => collect_expr_calls(value, rules, out),
        ExprKind::Try(inner) | ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => {
            collect_expr_calls(inner, rules, out);
        }
        _ => {}
    }
}

pub(super) fn block_has_break(block: &Block) -> bool {
    block.statements.iter().any(stmt_has_break)
}

fn stmt_has_break(statement: &Stmt) -> bool {
    match &statement.kind {
        StmtKind::Let(let_stmt) => let_stmt.init.as_ref().is_some_and(expr_has_break),
        StmtKind::Expr(expr) => expr_has_break(expr),
        StmtKind::ForRange(_) | StmtKind::ForC(_) | StmtKind::While { .. } | StmtKind::Loop(_) => {
            false
        }
    }
}

fn expr_has_break(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Break => true,
        ExprKind::Binary { left, right, .. } => expr_has_break(left) || expr_has_break(right),
        ExprKind::Unary { operand, .. } => expr_has_break(operand),
        ExprKind::Call { callee, args } => {
            expr_has_break(callee) || args.iter().any(expr_has_break)
        }
        ExprKind::Member { object, .. } => expr_has_break(object),
        ExprKind::Index { object, index } => expr_has_break(object) || expr_has_break(index),
        ExprKind::Array(elements) => elements.iter().any(expr_has_break),
        ExprKind::ArrayRepeat { element, .. } => expr_has_break(element),
        ExprKind::StructLiteral { fields, .. } => {
            fields.iter().any(|field| expr_has_break(&field.value))
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            expr_has_break(condition)
                || block_has_break(then_branch)
                || else_branch.as_deref().is_some_and(expr_has_break)
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_has_break(scrutinee)
                || arms.iter().any(|arm| {
                    arm.guard.as_ref().is_some_and(expr_has_break) || expr_has_break(&arm.body)
                })
        }
        ExprKind::Block(block) => block_has_break(block),
        ExprKind::Range { start, end, .. } => {
            start.as_deref().is_some_and(expr_has_break)
                || end.as_deref().is_some_and(expr_has_break)
        }
        ExprKind::Assign { target, value, .. } => expr_has_break(target) || expr_has_break(value),
        ExprKind::Return(Some(value)) => expr_has_break(value),
        ExprKind::Try(inner) | ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => {
            expr_has_break(inner)
        }
        _ => false,
    }
}
