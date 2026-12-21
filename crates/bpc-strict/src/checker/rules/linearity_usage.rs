use super::index::Index;
use super::linearity::{LinearityInfo, ResourceOrigin, is_release_builtin};
use super::linearity_taint::expr_origins;
use bpc_parser::ast::{Block, Expr, ExprKind, Stmt, StmtKind};
use bpc_resolver::{DefId, DefKind};
use std::collections::{BTreeMap, BTreeSet};

type Provenance = BTreeMap<DefId, BTreeSet<ResourceOrigin>>;

#[derive(Default)]
pub(super) struct ReturnUsage {
    pub fresh: bool,
    pub params: BTreeSet<DefId>,
}

pub(super) fn scan_block_usage(
    block: &Block,
    index: &Index,
    info: &LinearityInfo,
    provenance: &Provenance,
    returns: &mut ReturnUsage,
    consumed: &mut BTreeSet<DefId>,
) {
    for statement in &block.statements {
        scan_stmt_usage(statement, index, info, provenance, returns, consumed);
    }
}

fn mark_origins(origins: BTreeSet<ResourceOrigin>, consumed: &mut BTreeSet<DefId>) {
    for origin in origins {
        if let ResourceOrigin::Param(id) = origin {
            consumed.insert(id);
        }
    }
}

fn scan_stmt_usage(
    statement: &Stmt,
    index: &Index,
    info: &LinearityInfo,
    provenance: &Provenance,
    returns: &mut ReturnUsage,
    consumed: &mut BTreeSet<DefId>,
) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &let_stmt.init {
                scan_expr_usage(init, index, info, provenance, returns, consumed);
            }
        }
        StmtKind::Expr(expr) => {
            scan_expr_usage(expr, index, info, provenance, returns, consumed);
        }
        StmtKind::ForRange(for_range) => {
            scan_expr_usage(&for_range.start, index, info, provenance, returns, consumed);
            scan_expr_usage(&for_range.end, index, info, provenance, returns, consumed);
            scan_block_usage(&for_range.body, index, info, provenance, returns, consumed);
        }
        StmtKind::ForC(for_c) => {
            scan_stmt_usage(&for_c.init, index, info, provenance, returns, consumed);
            scan_expr_usage(&for_c.condition, index, info, provenance, returns, consumed);
            scan_stmt_usage(&for_c.step, index, info, provenance, returns, consumed);
            scan_block_usage(&for_c.body, index, info, provenance, returns, consumed);
        }
        StmtKind::While { condition, body } => {
            scan_expr_usage(condition, index, info, provenance, returns, consumed);
            scan_block_usage(body, index, info, provenance, returns, consumed);
        }
        StmtKind::Loop(body) => {
            scan_block_usage(body, index, info, provenance, returns, consumed);
        }
    }
}

fn scan_expr_usage(
    expr: &Expr,
    index: &Index,
    info: &LinearityInfo,
    provenance: &Provenance,
    returns: &mut ReturnUsage,
    consumed: &mut BTreeSet<DefId>,
) {
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            scan_call_usage(callee, args, index, info, provenance, consumed);
            scan_expr_usage(callee, index, info, provenance, returns, consumed);
            for arg in args {
                scan_expr_usage(arg, index, info, provenance, returns, consumed);
            }
        }
        ExprKind::Return(Some(value)) => {
            let origins = expr_origins(value, index, info, provenance);
            if origins.contains(&ResourceOrigin::Fresh) {
                returns.fresh = true;
            }
            for origin in &origins {
                if let ResourceOrigin::Param(id) = origin {
                    returns.params.insert(*id);
                }
            }
            scan_expr_usage(value, index, info, provenance, returns, consumed);
        }
        ExprKind::Binary { left, right, .. } => {
            scan_expr_usage(left, index, info, provenance, returns, consumed);
            scan_expr_usage(right, index, info, provenance, returns, consumed);
        }
        ExprKind::Unary { operand, .. } => {
            scan_expr_usage(operand, index, info, provenance, returns, consumed);
        }
        ExprKind::Member { object, .. } => {
            scan_expr_usage(object, index, info, provenance, returns, consumed);
        }
        ExprKind::Index {
            object,
            index: subscript,
        } => {
            scan_expr_usage(object, index, info, provenance, returns, consumed);
            scan_expr_usage(subscript, index, info, provenance, returns, consumed);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                scan_expr_usage(element, index, info, provenance, returns, consumed);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => {
            scan_expr_usage(element, index, info, provenance, returns, consumed);
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                scan_expr_usage(&field.value, index, info, provenance, returns, consumed);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            scan_expr_usage(condition, index, info, provenance, returns, consumed);
            scan_block_usage(then_branch, index, info, provenance, returns, consumed);
            if let Some(branch) = else_branch {
                scan_expr_usage(branch, index, info, provenance, returns, consumed);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            scan_expr_usage(scrutinee, index, info, provenance, returns, consumed);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr_usage(guard, index, info, provenance, returns, consumed);
                }
                scan_expr_usage(&arm.body, index, info, provenance, returns, consumed);
            }
        }
        ExprKind::Block(block) => {
            scan_block_usage(block, index, info, provenance, returns, consumed);
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                scan_expr_usage(start, index, info, provenance, returns, consumed);
            }
            if let Some(end) = end {
                scan_expr_usage(end, index, info, provenance, returns, consumed);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            scan_expr_usage(target, index, info, provenance, returns, consumed);
            scan_expr_usage(value, index, info, provenance, returns, consumed);
        }
        ExprKind::Try(inner) | ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => {
            scan_expr_usage(inner, index, info, provenance, returns, consumed);
        }
        _ => {}
    }
}

fn scan_call_usage(
    callee: &Expr,
    args: &[Expr],
    index: &Index,
    info: &LinearityInfo,
    provenance: &Provenance,
    consumed: &mut BTreeSet<DefId>,
) {
    let ExprKind::Identifier(name) = &callee.kind else {
        return;
    };
    let Some(id) = index.ref_at(callee.span) else {
        return;
    };
    match index.def_kind(id) {
        Some(DefKind::BuiltinFunction) => {
            if is_release_builtin(name)
                && let Some(first) = args.first()
            {
                mark_origins(expr_origins(first, index, info, provenance), consumed);
            }
        }
        Some(DefKind::Function) => {
            for (position, arg) in args.iter().enumerate() {
                if info.consumes_resource(id, position) {
                    mark_origins(expr_origins(arg, index, info, provenance), consumed);
                }
            }
        }
        _ => {}
    }
}
