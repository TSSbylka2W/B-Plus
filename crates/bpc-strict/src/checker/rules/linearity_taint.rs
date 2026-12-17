use super::index::Index;
use super::linearity::{
    LinearityInfo, MAX_LINEARITY_ITERATIONS, ResourceOrigin, fresh_kind, is_escaping_cast,
    is_local_or_param,
};
use bpc_parser::ast::{Block, Expr, ExprKind, FunctionItem, Stmt, StmtKind};
use bpc_resolver::{DefId, DefKind};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn taint_fixpoint(
    function: &FunctionItem,
    param_ids: &[DefId],
    index: &Index,
    info: &LinearityInfo,
) -> BTreeMap<DefId, BTreeSet<ResourceOrigin>> {
    let mut provenance: BTreeMap<DefId, BTreeSet<ResourceOrigin>> = BTreeMap::new();
    for param_id in param_ids {
        let mut origins = BTreeSet::new();
        origins.insert(ResourceOrigin::Param(*param_id));
        provenance.insert(*param_id, origins);
    }
    for _ in 0..MAX_LINEARITY_ITERATIONS {
        let mut updates = Vec::new();
        collect_taint_block(&function.body, index, info, &provenance, &mut updates);
        let mut changed = false;
        for (target, origins) in updates {
            let entry = provenance.entry(target).or_default();
            let before = entry.len();
            entry.extend(origins);
            if entry.len() != before {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    provenance
}

fn collect_taint_block(
    block: &Block,
    index: &Index,
    info: &LinearityInfo,
    provenance: &BTreeMap<DefId, BTreeSet<ResourceOrigin>>,
    updates: &mut Vec<(DefId, BTreeSet<ResourceOrigin>)>,
) {
    for statement in &block.statements {
        collect_taint_stmt(statement, index, info, provenance, updates);
    }
}

fn collect_taint_stmt(
    statement: &Stmt,
    index: &Index,
    info: &LinearityInfo,
    provenance: &BTreeMap<DefId, BTreeSet<ResourceOrigin>>,
    updates: &mut Vec<(DefId, BTreeSet<ResourceOrigin>)>,
) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &let_stmt.init {
                let origins = expr_origins(init, index, info, provenance);
                if let Some(id) = index.local_at(statement.span, &let_stmt.name) {
                    updates.push((id, origins));
                }
                collect_taint_expr(init, index, info, provenance, updates);
            }
        }
        StmtKind::Expr(expr) => collect_taint_expr(expr, index, info, provenance, updates),
        StmtKind::ForRange(for_range) => {
            collect_taint_expr(&for_range.start, index, info, provenance, updates);
            collect_taint_expr(&for_range.end, index, info, provenance, updates);
            collect_taint_block(&for_range.body, index, info, provenance, updates);
        }
        StmtKind::ForC(for_c) => {
            collect_taint_stmt(&for_c.init, index, info, provenance, updates);
            collect_taint_expr(&for_c.condition, index, info, provenance, updates);
            collect_taint_stmt(&for_c.step, index, info, provenance, updates);
            collect_taint_block(&for_c.body, index, info, provenance, updates);
        }
        StmtKind::While { condition, body } => {
            collect_taint_expr(condition, index, info, provenance, updates);
            collect_taint_block(body, index, info, provenance, updates);
        }
        StmtKind::Loop(body) => collect_taint_block(body, index, info, provenance, updates),
    }
}

fn collect_taint_expr(
    expr: &Expr,
    index: &Index,
    info: &LinearityInfo,
    provenance: &BTreeMap<DefId, BTreeSet<ResourceOrigin>>,
    updates: &mut Vec<(DefId, BTreeSet<ResourceOrigin>)>,
) {
    match &expr.kind {
        ExprKind::Assign { target, value, .. } => {
            if let ExprKind::Identifier(_) = &target.kind
                && let Some(id) = index.ref_at(target.span)
            {
                let origins = expr_origins(value, index, info, provenance);
                updates.push((id, origins));
            }
            collect_taint_expr(target, index, info, provenance, updates);
            collect_taint_expr(value, index, info, provenance, updates);
        }
        ExprKind::Binary { left, right, .. } => {
            collect_taint_expr(left, index, info, provenance, updates);
            collect_taint_expr(right, index, info, provenance, updates);
        }
        ExprKind::Unary { operand, .. } => {
            collect_taint_expr(operand, index, info, provenance, updates);
        }
        ExprKind::Call { callee, args } => {
            collect_taint_expr(callee, index, info, provenance, updates);
            for arg in args {
                collect_taint_expr(arg, index, info, provenance, updates);
            }
        }
        ExprKind::Member { object, .. } => {
            collect_taint_expr(object, index, info, provenance, updates);
        }
        ExprKind::Index {
            object,
            index: subscript,
        } => {
            collect_taint_expr(object, index, info, provenance, updates);
            collect_taint_expr(subscript, index, info, provenance, updates);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                collect_taint_expr(element, index, info, provenance, updates);
            }
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                collect_taint_expr(&field.value, index, info, provenance, updates);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_taint_expr(condition, index, info, provenance, updates);
            collect_taint_block(then_branch, index, info, provenance, updates);
            if let Some(branch) = else_branch {
                collect_taint_expr(branch, index, info, provenance, updates);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_taint_expr(scrutinee, index, info, provenance, updates);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    collect_taint_expr(guard, index, info, provenance, updates);
                }
                collect_taint_expr(&arm.body, index, info, provenance, updates);
            }
        }
        ExprKind::Block(block) => collect_taint_block(block, index, info, provenance, updates),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_taint_expr(start, index, info, provenance, updates);
            }
            if let Some(end) = end {
                collect_taint_expr(end, index, info, provenance, updates);
            }
        }
        ExprKind::Return(Some(value)) => {
            collect_taint_expr(value, index, info, provenance, updates);
        }
        ExprKind::Try(inner) | ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => {
            collect_taint_expr(inner, index, info, provenance, updates);
        }
        _ => {}
    }
}

pub(super) fn expr_origins(
    expr: &Expr,
    index: &Index,
    info: &LinearityInfo,
    provenance: &BTreeMap<DefId, BTreeSet<ResourceOrigin>>,
) -> BTreeSet<ResourceOrigin> {
    match &expr.kind {
        ExprKind::Identifier(_) => identifier_origins(expr, index, provenance),
        ExprKind::Call { callee, args } => call_origins(callee, args, index, info, provenance),
        ExprKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            let mut origins = block_origins(then_branch, index, info, provenance);
            if let Some(branch) = else_branch {
                origins.extend(expr_origins(branch, index, info, provenance));
            }
            origins
        }
        ExprKind::Match { arms, .. } => {
            let mut origins = BTreeSet::new();
            for arm in arms {
                origins.extend(expr_origins(&arm.body, index, info, provenance));
            }
            origins
        }
        ExprKind::Block(block) => block_origins(block, index, info, provenance),
        ExprKind::Paren(inner) | ExprKind::Try(inner) => {
            expr_origins(inner, index, info, provenance)
        }
        ExprKind::Cast { operand, target } => {
            if is_escaping_cast(target) {
                BTreeSet::new()
            } else {
                expr_origins(operand, index, info, provenance)
            }
        }
        _ => BTreeSet::new(),
    }
}

fn identifier_origins(
    expr: &Expr,
    index: &Index,
    provenance: &BTreeMap<DefId, BTreeSet<ResourceOrigin>>,
) -> BTreeSet<ResourceOrigin> {
    let Some(id) = index.ref_at(expr.span) else {
        return BTreeSet::new();
    };
    if !is_local_or_param(index.def_kind(id)) {
        return BTreeSet::new();
    }
    provenance.get(&id).cloned().unwrap_or_default()
}

fn block_origins(
    block: &Block,
    index: &Index,
    info: &LinearityInfo,
    provenance: &BTreeMap<DefId, BTreeSet<ResourceOrigin>>,
) -> BTreeSet<ResourceOrigin> {
    let mut origins = BTreeSet::new();
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::Expr(expr) => {
                origins.extend(expr_origins(expr, index, info, provenance));
            }
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    origins.extend(expr_origins(init, index, info, provenance));
                }
            }
            StmtKind::ForRange(for_range) => {
                origins.extend(block_origins(&for_range.body, index, info, provenance));
            }
            StmtKind::ForC(for_c) => {
                origins.extend(block_origins(&for_c.body, index, info, provenance));
            }
            StmtKind::While { body, .. } | StmtKind::Loop(body) => {
                origins.extend(block_origins(body, index, info, provenance));
            }
        }
    }
    origins
}

fn call_origins(
    callee: &Expr,
    args: &[Expr],
    index: &Index,
    info: &LinearityInfo,
    provenance: &BTreeMap<DefId, BTreeSet<ResourceOrigin>>,
) -> BTreeSet<ResourceOrigin> {
    let ExprKind::Identifier(name) = &callee.kind else {
        return BTreeSet::new();
    };
    let Some(id) = index.ref_at(callee.span) else {
        return BTreeSet::new();
    };
    match index.def_kind(id) {
        Some(DefKind::BuiltinFunction) => {
            let mut origins = BTreeSet::new();
            if fresh_kind(name).is_some() {
                origins.insert(ResourceOrigin::Fresh);
            }
            origins
        }
        Some(DefKind::Function) => {
            let mut origins = BTreeSet::new();
            if info.returns_fresh(id) {
                origins.insert(ResourceOrigin::Fresh);
            }
            for (position, arg) in args.iter().enumerate() {
                if info.returns_param(id, position) {
                    origins.extend(expr_origins(arg, index, info, provenance));
                }
            }
            origins
        }
        _ => BTreeSet::new(),
    }
}
