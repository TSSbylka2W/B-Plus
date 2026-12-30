use super::taint_deps::{Deps, Taint, add_deps, deps};
use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, ItemKind, Stmt, StmtKind, UnaryOp};

pub(super) fn block_deps(block: &Block, taint: &Taint) -> Deps {
    let mut local = taint.clone();
    let mut used = Deps::new();
    let params: Deps = taint.keys().cloned().collect();
    flow_block(block, &params, &mut local, &mut used);
    used
}

fn join_taint(taint: &mut Taint, other: &Taint) {
    for (name, deps) in other {
        taint
            .entry(name.clone())
            .or_default()
            .extend(deps.iter().cloned());
    }
}

fn set_var(taint: &mut Taint, name: &str, value: Deps) {
    if value.is_empty() {
        taint.remove(name);
    } else {
        taint.insert(name.to_owned(), value);
    }
}

fn target_index_deps(target: &Expr, taint: &Taint) -> Deps {
    match &target.kind {
        ExprKind::Index { index, .. } => deps(index, taint),
        ExprKind::Member { object, .. } => target_index_deps(object, taint),
        ExprKind::Unary {
            op: UnaryOp::Dereference,
            operand,
        } => deps(operand, taint),
        _ => Deps::new(),
    }
}

fn assign_flow(target: &Expr, value: &Expr, params: &Deps, taint: &mut Taint, used: &mut Deps) {
    let value_deps = deps(value, taint);
    if let ExprKind::Identifier(name) = &target.kind {
        if params.contains(name) {
            add_deps(used, &value_deps);
        } else {
            set_var(taint, name, value_deps);
        }
        return;
    }
    add_deps(used, &value_deps);
    add_deps(used, &target_index_deps(target, taint));
}

fn effect_builtin(expr: &Expr) -> bool {
    let ExprKind::Call { callee, .. } = &expr.kind else {
        return false;
    };
    let ExprKind::Identifier(name) = &callee.kind else {
        return false;
    };
    name.starts_with("mmio_write_")
        || name.starts_with("mem_write_")
        || name.starts_with("write_cr")
}

fn expr_stmt(expr: &Expr, params: &Deps, taint: &mut Taint, used: &mut Deps, escape: bool) {
    match &expr.kind {
        ExprKind::Return(Some(value)) => add_deps(used, &deps(value, taint)),
        ExprKind::Return(None) | ExprKind::Break | ExprKind::Continue => {}
        ExprKind::Assign { target, value, .. } => assign_flow(target, value, params, taint, used),
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            add_deps(used, &deps(condition, taint));
            let mut then_taint = taint.clone();
            flow_block(then_branch, params, &mut then_taint, used);
            join_taint(taint, &then_taint);
            if let Some(branch) = else_branch {
                if let ExprKind::Block(block) = &branch.kind {
                    let mut else_taint = taint.clone();
                    flow_block(block, params, &mut else_taint, used);
                    join_taint(taint, &else_taint);
                } else {
                    expr_stmt(branch, params, taint, used, escape);
                }
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            add_deps(used, &deps(scrutinee, taint));
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    add_deps(used, &deps(guard, taint));
                }
                if let ExprKind::Block(block) = &arm.body.kind {
                    let mut arm_taint = taint.clone();
                    flow_block(block, params, &mut arm_taint, used);
                    join_taint(taint, &arm_taint);
                } else if let ExprKind::Return(Some(value)) = &arm.body.kind {
                    add_deps(used, &deps(value, taint));
                } else if escape {
                    add_deps(used, &deps(&arm.body, taint));
                }
            }
        }
        ExprKind::Block(block) => {
            let mut inner = taint.clone();
            flow_block(block, params, &mut inner, used);
        }
        _ => {
            if escape || effect_builtin(expr) {
                add_deps(used, &deps(expr, taint));
            }
        }
    }
}

fn flow_stmt(statement: &Stmt, params: &Deps, taint: &mut Taint, used: &mut Deps, tail: bool) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            let value = let_stmt
                .init
                .as_ref()
                .map_or_default(|init| deps(init, taint));
            if let_stmt.name != "_" {
                set_var(taint, &let_stmt.name, value);
            }
        }
        StmtKind::Expr(expr) => {
            let escape = tail || matches!(expr.kind, ExprKind::Return(_));
            expr_stmt(expr, params, taint, used, escape);
        }
        StmtKind::ForRange(for_range) => {
            add_deps(used, &deps(&for_range.start, taint));
            add_deps(used, &deps(&for_range.end, taint));
            let mut inner = taint.clone();
            flow_block(&for_range.body, params, &mut inner, used);
            join_taint(taint, &inner);
        }
        StmtKind::ForC(for_c) => {
            flow_stmt(&for_c.init, params, taint, used, false);
            add_deps(used, &deps(&for_c.condition, taint));
            flow_stmt(&for_c.step, params, taint, used, false);
            let mut inner = taint.clone();
            flow_block(&for_c.body, params, &mut inner, used);
            join_taint(taint, &inner);
        }
        StmtKind::While { condition, body } => {
            add_deps(used, &deps(condition, taint));
            let mut inner = taint.clone();
            flow_block(body, params, &mut inner, used);
            join_taint(taint, &inner);
        }
        StmtKind::Loop(body) => {
            let mut inner = taint.clone();
            flow_block(body, params, &mut inner, used);
            join_taint(taint, &inner);
        }
    }
}

fn flow_block(block: &Block, params: &Deps, taint: &mut Taint, used: &mut Deps) {
    let last = block.statements.len().saturating_sub(1);
    for (index, statement) in block.statements.iter().enumerate() {
        let is_tail = index == last
            && matches!(&statement.kind, StmtKind::Expr(expr) if !matches!(expr.kind, ExprKind::Assign { .. } | ExprKind::Return(_)));
        flow_stmt(statement, params, taint, used, is_tail);
    }
}
fn check_function(
    ctx: &Context<'_>,
    function: &bpc_parser::ast::FunctionItem,
    span: bpc_diagnostics::ByteSpan,
    out: &mut Vec<Diagnostic>,
) {
    if function.params.is_empty()
        || function.name == "main"
        || function.name.starts_with("__bplus_test_")
    {
        return;
    }
    let params: Deps = function
        .params
        .iter()
        .map(|param| param.name.clone())
        .collect();
    let mut taint: Taint = params
        .iter()
        .map(|name| (name.clone(), Deps::from([name.clone()])))
        .collect();
    let mut used = Deps::new();
    flow_block(&function.body, &params, &mut taint, &mut used);
    for param in &function.params {
        if used.contains(&param.name) {
            continue;
        }
        push(
            ctx,
            out,
            "E0532",
            format!(
                "parameter `{}` of `{}` has no real dataflow into the result or memory state",
                param.name, function.name
            ),
            span,
            "feed the parameter into the returned value, a written `mut view`, or a real effect; `let _ = param` and `param * 0` are not uses",
        );
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        if let ItemKind::Function(function) = &item.kind {
            check_function(ctx, function, item.span, out);
        }
    }
}
