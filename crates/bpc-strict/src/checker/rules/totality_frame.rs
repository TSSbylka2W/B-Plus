use super::index::resolve_type_expr;
use bpc_parser::ast::{
    Block, Expr, ExprKind, FieldInit, ForCStmt, ForRangeStmt, FunctionItem, Stmt, StmtKind,
};
use bpc_resolver::Resolution;
use bpc_typecheck::{CheckedProgram, Ty};
use std::collections::BTreeSet;

pub(super) fn frame_bytes_function(
    function: &FunctionItem,
    checked: &CheckedProgram,
    resolution: &Resolution,
) -> i128 {
    let params: i128 = function
        .params
        .iter()
        .map(|param| {
            let ty = resolve_type_expr(&param.ty, resolution);
            i128::from(checked.layouts().size_of(&ty))
        })
        .sum();
    params + frame_bytes_block(&function.body, checked, resolution)
}

fn expr_bytes(expr: &Expr, checked: &CheckedProgram) -> i128 {
    let ty = checked.ty_of_expr(expr).cloned().unwrap_or(Ty::Any);
    i128::from(checked.layouts().size_of(&ty))
}

pub(super) fn frame_bytes_block(
    block: &Block,
    checked: &CheckedProgram,
    resolution: &Resolution,
) -> i128 {
    frame_bytes_statements(&block.statements, checked, resolution)
}

pub(super) fn frame_bytes_statements(
    statements: &[Stmt],
    checked: &CheckedProgram,
    resolution: &Resolution,
) -> i128 {
    let arenas = arena_names(statements);
    statements
        .iter()
        .map(|statement| frame_bytes_stmt(statement, checked, resolution, &arenas))
        .sum()
}

fn arena_names(statements: &[Stmt]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for statement in statements {
        if let StmtKind::Let(let_stmt) = &statement.kind
            && let Some(rest) = let_stmt.name.strip_prefix("__bpc_arena_off_")
            && let Some((_, arena)) = rest.split_once('_')
        {
            names.insert(arena.to_owned());
        }
    }
    names
}

fn frame_bytes_stmt(
    statement: &Stmt,
    checked: &CheckedProgram,
    resolution: &Resolution,
    arenas: &BTreeSet<String>,
) -> i128 {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            let ty = match (&let_stmt.ty, &let_stmt.init) {
                (Some(annotated), _) => resolve_type_expr(annotated, resolution),
                (None, Some(init)) => checked.ty_of_expr(init).cloned().unwrap_or(Ty::Any),
                (None, None) => Ty::Any,
            };
            let size = if arenas.contains(&let_stmt.name) {
                0
            } else {
                i128::from(checked.layouts().size_of(&ty))
            };
            let nested = let_stmt
                .init
                .as_ref()
                .map_or(0, |init| frame_bytes_expr(init, checked, resolution));
            size + nested
        }
        StmtKind::Expr(expr) => frame_bytes_expr(expr, checked, resolution),
        StmtKind::ForRange(for_range) => frame_bytes_for_range(for_range, checked, resolution),
        StmtKind::ForC(for_c) => frame_bytes_for_c(for_c, checked, resolution, arenas),
        StmtKind::While { condition, body } => {
            frame_bytes_expr(condition, checked, resolution)
                + frame_bytes_block(body, checked, resolution)
        }
        StmtKind::Loop(body) => frame_bytes_block(body, checked, resolution),
    }
}

fn frame_bytes_for_range(
    for_range: &ForRangeStmt,
    checked: &CheckedProgram,
    resolution: &Resolution,
) -> i128 {
    frame_bytes_expr(&for_range.start, checked, resolution)
        + frame_bytes_expr(&for_range.end, checked, resolution)
        + frame_bytes_block(&for_range.body, checked, resolution)
}

fn frame_bytes_for_c(
    for_c: &ForCStmt,
    checked: &CheckedProgram,
    resolution: &Resolution,
    arenas: &BTreeSet<String>,
) -> i128 {
    frame_bytes_stmt(&for_c.init, checked, resolution, arenas)
        + frame_bytes_expr(&for_c.condition, checked, resolution)
        + frame_bytes_stmt(&for_c.step, checked, resolution, arenas)
        + frame_bytes_block(&for_c.body, checked, resolution)
}

fn frame_bytes_fields(
    fields: &[FieldInit],
    checked: &CheckedProgram,
    resolution: &Resolution,
) -> i128 {
    fields
        .iter()
        .map(|field| frame_bytes_expr(&field.value, checked, resolution))
        .sum()
}

fn frame_bytes_expr(expr: &Expr, checked: &CheckedProgram, resolution: &Resolution) -> i128 {
    match &expr.kind {
        ExprKind::Binary { left, right, .. } => {
            frame_bytes_expr(left, checked, resolution)
                + frame_bytes_expr(right, checked, resolution)
        }
        ExprKind::Unary { operand, .. } => frame_bytes_expr(operand, checked, resolution),
        ExprKind::Call { callee, args } => {
            expr_bytes(expr, checked)
                + frame_bytes_expr(callee, checked, resolution)
                + args
                    .iter()
                    .map(|arg| frame_bytes_expr(arg, checked, resolution))
                    .sum::<i128>()
        }
        ExprKind::Member { object, .. } => frame_bytes_expr(object, checked, resolution),
        ExprKind::Index { object, index } => {
            frame_bytes_expr(object, checked, resolution)
                + frame_bytes_expr(index, checked, resolution)
        }
        ExprKind::Array(elements) => {
            expr_bytes(expr, checked)
                + elements
                    .iter()
                    .map(|element| frame_bytes_expr(element, checked, resolution))
                    .sum::<i128>()
        }
        ExprKind::ArrayRepeat { element, count } => {
            expr_bytes(expr, checked)
                + i128::from(*count) * frame_bytes_expr(element, checked, resolution)
        }
        ExprKind::StructLiteral { fields, .. } => {
            expr_bytes(expr, checked) + frame_bytes_fields(fields, checked, resolution)
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            frame_bytes_expr(condition, checked, resolution)
                + frame_bytes_block(then_branch, checked, resolution)
                + else_branch
                    .as_deref()
                    .map_or(0, |branch| frame_bytes_expr(branch, checked, resolution))
        }
        ExprKind::Match { scrutinee, arms } => {
            frame_bytes_expr(scrutinee, checked, resolution)
                + arms
                    .iter()
                    .map(|arm| {
                        arm.guard
                            .as_ref()
                            .map_or(0, |guard| frame_bytes_expr(guard, checked, resolution))
                            + frame_bytes_expr(&arm.body, checked, resolution)
                    })
                    .sum::<i128>()
        }
        ExprKind::Block(block) => frame_bytes_block(block, checked, resolution),
        ExprKind::Range { start, end, .. } => {
            start
                .as_deref()
                .map_or(0, |value| frame_bytes_expr(value, checked, resolution))
                + end
                    .as_deref()
                    .map_or(0, |value| frame_bytes_expr(value, checked, resolution))
        }
        ExprKind::Assign { target, value, .. } => {
            frame_bytes_expr(target, checked, resolution)
                + frame_bytes_expr(value, checked, resolution)
        }
        ExprKind::Return(Some(value)) => frame_bytes_expr(value, checked, resolution),
        ExprKind::Try(inner) | ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => {
            frame_bytes_expr(inner, checked, resolution)
        }
        _ => 0,
    }
}
