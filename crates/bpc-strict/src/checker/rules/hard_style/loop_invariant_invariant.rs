use super::Context;
use bpc_parser::ast::{Block, Expr, ExprKind, Stmt, StmtKind};
use bpc_typecheck::Ty;
use std::collections::BTreeSet;

fn root_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name),
        ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => root_name(object),
        _ => None,
    }
}
pub(super) fn collect_mutations_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    if let ExprKind::Assign { target, .. } = &expr.kind
        && let Some(name) = root_name(target)
    {
        out.insert(name.to_owned());
    }
}
fn collect_decls_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match &expr.kind {
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            collect_decls_block(then_branch, out);
            if let Some(branch) = else_branch {
                collect_decls_expr(branch, out);
            }
        }
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                collect_decls_expr(&arm.body, out);
            }
        }
        ExprKind::Block(block) => collect_decls_block(block, out),
        _ => {}
    }
}
pub(super) fn collect_decls_stmt(statement: &Stmt, out: &mut BTreeSet<String>) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            out.insert(binding.name.clone());
        }
        StmtKind::Expr(expr) => collect_decls_expr(expr, out),
        StmtKind::ForRange(range) => {
            out.insert(range.name.clone());
            collect_decls_block(&range.body, out);
        }
        StmtKind::ForC(loop_stmt) => {
            collect_decls_stmt(&loop_stmt.init, out);
            collect_decls_block(&loop_stmt.body, out);
        }
        StmtKind::While { body, .. } | StmtKind::Loop(body) => collect_decls_block(body, out),
    }
}
pub(super) fn collect_decls_block(block: &Block, out: &mut BTreeSet<String>) {
    for statement in &block.statements {
        collect_decls_stmt(statement, out);
    }
}
pub(super) fn invariant_expr(
    expr: &Expr,
    mutated: &BTreeSet<String>,
    local: &BTreeSet<String>,
) -> bool {
    match &expr.kind {
        ExprKind::Literal(_) | ExprKind::Sizeof(_) | ExprKind::Alignof(_) => true,
        ExprKind::Identifier(name) => !mutated.contains(name) && !local.contains(name),
        ExprKind::Member { object, .. } => invariant_expr(object, mutated, local),
        ExprKind::Index { object, index } => {
            invariant_expr(object, mutated, local) && invariant_expr(index, mutated, local)
        }
        ExprKind::Binary { left, right, .. } => {
            invariant_expr(left, mutated, local) && invariant_expr(right, mutated, local)
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Cast { operand, .. } => invariant_expr(operand, mutated, local),
        _ => false,
    }
}
fn callee_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } => Some(name),
        _ => None,
    }
}
fn sign_like(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("sign")
        || lower.contains("negat")
        || lower.contains("scale")
        || lower.contains("multipl")
        || lower.contains("direction")
        || lower.contains("flip")
        || lower.contains("_mul")
}
fn flag_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("neg")
        || lower.contains("sign")
        || lower.contains("flag")
        || lower.contains("invert")
        || lower.contains("reverse")
        || lower.contains("positive")
        || lower.contains("direction")
        || lower.contains("enabled")
}
pub(super) fn invariant_flag_call(
    ctx: &Context<'_>,
    expr: &Expr,
    mutated: &BTreeSet<String>,
    local: &BTreeSet<String>,
) -> bool {
    let ExprKind::Call { callee, args } = &expr.kind else {
        return false;
    };
    let Some(name) = callee_name(callee) else {
        return false;
    };
    if !sign_like(name) {
        return false;
    }
    args.iter().any(|argument| {
        let ExprKind::Identifier(identifier) = &argument.kind else {
            return false;
        };
        if !invariant_expr(argument, mutated, local) {
            return false;
        }
        ctx.expr_ty(argument) == Ty::Bool || flag_name(identifier)
    })
}
