use super::super::extended::walk;
use super::{Context, push_with_fix};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{
    AssignOp, Block, Expr, ExprKind, ItemKind, LetKeyword, Stmt, StmtKind, UnaryOp,
};
use std::collections::BTreeSet;

fn mark_target(expr: &Expr, mutated: &mut BTreeSet<String>) {
    match &expr.kind {
        ExprKind::Identifier(name) => {
            mutated.insert(name.clone());
        }
        ExprKind::Index { object, .. } | ExprKind::Member { object, .. } => {
            mark_target(object, mutated);
        }
        ExprKind::Paren(inner) => mark_target(inner, mutated),
        ExprKind::Unary {
            op: UnaryOp::Dereference,
            operand,
        } => mark_target(operand, mutated),
        _ => {}
    }
}

fn assigned_name(expr: &Expr, mutated: &mut BTreeSet<String>) {
    match &expr.kind {
        ExprKind::Assign { target, .. } => mark_target(target, mutated),
        ExprKind::Unary {
            op: UnaryOp::MutableReference,
            operand,
        } => mark_target(operand, mutated),
        _ => {}
    }
}

fn scan_expr(expr: &Expr, mutated: &mut BTreeSet<String>) {
    assigned_name(expr, mutated);
    walk::visit_expr(expr, &mut |inner| {
        if let ExprKind::Assign { target, .. } = &inner.kind {
            mark_target(target, mutated);
        }
        if let ExprKind::Unary {
            op: UnaryOp::MutableReference,
            operand,
        } = &inner.kind
        {
            mark_target(operand, mutated);
        }
    });
}

fn scan_stmt(statement: &Stmt, mutated: &mut BTreeSet<String>) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &let_stmt.init {
                scan_expr(init, mutated);
            }
        }
        StmtKind::Expr(expr) => scan_expr(expr, mutated),
        StmtKind::ForRange(for_range) => {
            scan_expr(&for_range.start, mutated);
            scan_expr(&for_range.end, mutated);
            scan_block(&for_range.body, mutated);
        }
        StmtKind::ForC(for_c) => {
            scan_stmt(&for_c.init, mutated);
            scan_expr(&for_c.condition, mutated);
            scan_stmt(&for_c.step, mutated);
            scan_block(&for_c.body, mutated);
        }
        StmtKind::While { condition, body } => {
            scan_expr(condition, mutated);
            scan_block(body, mutated);
        }
        StmtKind::Loop(body) => scan_block(body, mutated),
    }
}

fn scan_block(block: &Block, mutated: &mut BTreeSet<String>) {
    for statement in &block.statements {
        scan_stmt(statement, mutated);
    }
}

fn collect_vars(
    block: &Block,
    vars: &mut Vec<(String, bpc_diagnostics::ByteSpan, bpc_diagnostics::ByteSpan)>,
) {
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let_stmt.keyword == LetKeyword::Var {
                    vars.push((let_stmt.name.clone(), let_stmt.keyword_span, statement.span));
                }
                if let Some(init) = &let_stmt.init {
                    collect_vars_expr(init, vars);
                }
            }
            StmtKind::Expr(expr) => collect_vars_expr(expr, vars),
            StmtKind::ForRange(for_range) => collect_vars(&for_range.body, vars),
            StmtKind::ForC(for_c) => {
                let inner = vec![*for_c.init.clone()];
                for statement in &inner {
                    let block = Block {
                        statements: vec![statement.clone()],
                        span: statement.span,
                    };
                    collect_vars(&block, vars);
                }
                collect_vars(&for_c.body, vars);
            }
            StmtKind::While { body, .. } | StmtKind::Loop(body) => collect_vars(body, vars),
        }
    }
}

fn collect_vars_expr(
    expr: &Expr,
    vars: &mut Vec<(String, bpc_diagnostics::ByteSpan, bpc_diagnostics::ByteSpan)>,
) {
    walk::visit_expr(expr, &mut |inner| match &inner.kind {
        ExprKind::If { then_branch, .. } => collect_vars(then_branch, vars),
        ExprKind::Block(block) => collect_vars(block, vars),
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                if let ExprKind::Block(block) = &arm.body.kind {
                    collect_vars(block, vars);
                }
            }
        }
        _ => {}
    });
}

fn expr_mentions(expr: &Expr, name: &str) -> bool {
    let mut found = false;
    walk::visit_expr(expr, &mut |inner| {
        if let ExprKind::Identifier(identifier) = &inner.kind
            && identifier == name
        {
            found = true;
        }
    });
    found
}

fn stmt_mentions(statement: &Stmt, name: &str) -> bool {
    let mut found = false;
    walk::visit_stmt(statement, &mut |inner| {
        if let ExprKind::Identifier(identifier) = &inner.kind
            && identifier == name
        {
            found = true;
        }
    });
    found
}

fn overwritten_before_read(block: &Block, name: &str) -> bool {
    let mut declared = false;
    for statement in &block.statements {
        if let StmtKind::Let(let_stmt) = &statement.kind
            && let_stmt.name == name
        {
            declared = true;
            continue;
        }
        if !declared {
            continue;
        }
        if let StmtKind::Expr(expr) = &statement.kind
            && let ExprKind::Assign {
                target,
                op: AssignOp::Assign,
                value,
            } = &expr.kind
            && matches!(&target.kind, ExprKind::Identifier(identifier) if identifier == name)
        {
            if expr_mentions(value, name) {
                return false;
            }
            return true;
        }
        if stmt_mentions(statement, name) {
            return false;
        }
    }
    false
}

fn check_function(ctx: &Context<'_>, block: &Block, out: &mut Vec<Diagnostic>) {
    let mut mutated = BTreeSet::new();
    scan_block(block, &mut mutated);
    let mut vars = Vec::new();
    collect_vars(block, &mut vars);
    for (variable, keyword_span, _span) in vars {
        if overwritten_before_read(block, &variable) {
            push_with_fix(
                ctx,
                out,
                "E0539",
                format!(
                    "`var {variable}` only overwrites its initial value before any read; bind the value with immutable `let` instead"
                ),
                keyword_span,
                "replace `var` with `let` and compute the value directly in the declaration or a new immutable binding",
                ("replace `var` with `let`", "let"),
            );
            continue;
        }
        if mutated.contains(&variable) {
            continue;
        }
        push_with_fix(
            ctx,
            out,
            "E0539",
            format!("`var {variable}` is never mutated; declare it with immutable `let` instead"),
            keyword_span,
            "use `let` for values that never change; keep `var` only for local counters and accumulators mutated in a loop",
            ("replace `var` with `let`", "let"),
        );
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            check_function(ctx, &function.body, out);
        }
    }
    for test in ctx.program.tests() {
        check_function(ctx, &test.body, out);
    }
}
