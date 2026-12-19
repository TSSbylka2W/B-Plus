use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr, ExprKind, FunctionItem, Literal, StmtKind};
use std::collections::BTreeSet;

pub(super) fn collect_locals(block: &Block, out: &mut Vec<String>) {
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::Let(let_stmt) => out.push(let_stmt.name.clone()),
            StmtKind::Expr(expr) => collect_locals_expr(expr, out),
            StmtKind::ForRange(for_range) => {
                out.push(for_range.name.clone());
                collect_locals(&for_range.body, out);
            }
            StmtKind::ForC(for_c) => collect_locals(&for_c.body, out),
            StmtKind::While { body, .. } | StmtKind::Loop(body) => collect_locals(body, out),
        }
    }
}

fn collect_locals_expr(expr: &Expr, out: &mut Vec<String>) {
    match &expr.kind {
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            collect_locals(then_branch, out);
            if let Some(branch) = else_branch {
                collect_locals_expr(branch, out);
            }
        }
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                collect_locals_expr(&arm.body, out);
            }
        }
        ExprKind::Block(block) => collect_locals(block, out),
        _ => {}
    }
}

pub(super) fn bounded_vars(function: &FunctionItem, body: &Block) -> BTreeSet<String> {
    let mut bounded = BTreeSet::new();
    for param in &function.params {
        if let bpc_parser::ast::TypeExpr::Range { lo, hi, .. } = &param.ty
            && lo.as_const().is_some_and(|value| value >= 0)
            && hi.as_const().is_some()
        {
            bounded.insert(param.name.clone());
        }
        if let bpc_parser::ast::TypeExpr::Named(name) = &param.ty
            && bpc_typecheck::IntKind::from_name(name).is_some_and(|kind| !kind.is_signed())
        {
            bounded.insert(param.name.clone());
        }
    }
    for statement in &body.statements {
        if let StmtKind::Let(let_stmt) = &statement.kind
            && let Some(init) = &let_stmt.init
            && let ExprKind::Literal(Literal::Int(text)) = &init.kind
            && text.parse::<i128>().is_ok_and(|value| value >= 0)
        {
            bounded.insert(let_stmt.name.clone());
        }
    }
    bounded
}

pub(super) fn collect_loops<'a>(
    block: &'a Block,
    out: &mut Vec<(ByteSpan, Option<&'a Expr>, &'a Block)>,
) {
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::While { condition, body } => {
                out.push((statement.span, Some(condition), body));
                collect_loops(body, out);
            }
            StmtKind::Loop(body) => {
                out.push((statement.span, None, body));
                collect_loops(body, out);
            }
            StmtKind::Expr(expr) => collect_loops_expr(expr, out),
            StmtKind::ForRange(for_range) => collect_loops(&for_range.body, out),
            StmtKind::ForC(for_c) => collect_loops(&for_c.body, out),
            StmtKind::Let(_) => {}
        }
    }
}

fn collect_loops_expr<'a>(expr: &'a Expr, out: &mut Vec<(ByteSpan, Option<&'a Expr>, &'a Block)>) {
    match &expr.kind {
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            collect_loops(then_branch, out);
            if let Some(branch) = else_branch {
                collect_loops_expr(branch, out);
            }
        }
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                collect_loops_expr(&arm.body, out);
            }
        }
        ExprKind::Block(block) => collect_loops(block, out),
        _ => {}
    }
}

pub(super) fn collect_self_calls<'a>(
    block: &'a Block,
    name: &str,
    out: &mut Vec<(ByteSpan, &'a [Expr])>,
) {
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    collect_calls_expr(init, name, out);
                }
            }
            StmtKind::Expr(expr) => collect_calls_expr(expr, name, out),
            StmtKind::ForRange(for_range) => {
                collect_calls_expr(&for_range.start, name, out);
                collect_calls_expr(&for_range.end, name, out);
                collect_self_calls(&for_range.body, name, out);
            }
            StmtKind::ForC(for_c) => {
                collect_self_calls(&for_c.body, name, out);
            }
            StmtKind::While { condition, body } => {
                collect_calls_expr(condition, name, out);
                collect_self_calls(body, name, out);
            }
            StmtKind::Loop(body) => collect_self_calls(body, name, out),
        }
    }
}

fn collect_calls_expr<'a>(expr: &'a Expr, name: &str, out: &mut Vec<(ByteSpan, &'a [Expr])>) {
    if let ExprKind::Call { callee, args } = &expr.kind {
        if let ExprKind::Identifier(target) = &callee.kind
            && target == name
        {
            out.push((expr.span, args.as_slice()));
        }
        for arg in args {
            collect_calls_expr(arg, name, out);
        }
        collect_calls_expr(callee, name, out);
        return;
    }
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            collect_calls_expr(left, name, out);
            collect_calls_expr(right, name, out);
        }
        ExprKind::Unary { operand, .. } => collect_calls_expr(operand, name, out),
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_calls_expr(condition, name, out);
            collect_self_calls(then_branch, name, out);
            if let Some(branch) = else_branch {
                collect_calls_expr(branch, name, out);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_calls_expr(scrutinee, name, out);
            for arm in arms {
                collect_calls_expr(&arm.body, name, out);
            }
        }
        ExprKind::Block(block) => collect_self_calls(block, name, out),
        ExprKind::Assign { target, value, .. } => {
            collect_calls_expr(target, name, out);
            collect_calls_expr(value, name, out);
        }
        ExprKind::Return(Some(value)) => collect_calls_expr(value, name, out),
        ExprKind::Paren(inner) | ExprKind::Try(inner) => collect_calls_expr(inner, name, out),
        _ => {}
    }
}
