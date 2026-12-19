use super::super::Rules;
use super::super::domain::{Interval, State, add_const, max_lo, min_hi};
use super::interval::{self, Env};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{BinaryOp, ContractClause, ContractKind, Expr, ExprKind, FunctionItem};
use bpc_resolver::DefId;
use std::collections::BTreeMap;

pub(super) fn apply_requires(
    rules: &Rules<'_>,
    function: &FunctionItem,
    item_span: ByteSpan,
    state: &mut State,
) {
    for clause in &function.clauses {
        if clause.kind != ContractKind::Requires {
            continue;
        }
        let bindings = param_bindings(rules, function, item_span);
        let mut env = BTreeMap::new();
        for (name, id) in &bindings {
            if let Some(interval) = state.intervals.get(id).cloned() {
                env.insert(name.clone(), interval);
            }
        }
        let Some((name, op, other)) = comparison_parts(&clause.expr, &env) else {
            continue;
        };
        let Some(id) = bindings
            .into_iter()
            .find_map(|(param, id)| (param == name).then_some(id))
        else {
            continue;
        };
        let Some(other_interval) = interval::eval_expr(other, &env) else {
            continue;
        };
        let current = state
            .intervals
            .get(&id)
            .cloned()
            .unwrap_or_else(Interval::unknown);
        state
            .intervals
            .insert(id, refine(current, op, &other_interval));
    }
}

pub(super) fn param_bindings(
    rules: &Rules<'_>,
    function: &FunctionItem,
    item_span: ByteSpan,
) -> Vec<(String, DefId)> {
    function
        .params
        .iter()
        .filter_map(|param| {
            rules
                .index
                .local_at(item_span, &param.name)
                .map(|id| (param.name.clone(), id))
        })
        .collect()
}

pub(super) fn check_ensures(
    rules: &mut Rules<'_>,
    clauses: &[ContractClause],
    params: &[(String, DefId)],
    result: Option<&Interval>,
    state: &State,
    span: ByteSpan,
) {
    let mut env: Env = BTreeMap::new();
    for (name, id) in params {
        if let Some(interval) = state.intervals.get(id).cloned() {
            env.insert(name.clone(), interval);
        }
    }
    if let Some(interval) = result {
        env.insert("result".to_owned(), interval.clone());
    }
    for clause in clauses {
        if clause.kind != ContractKind::Ensures {
            continue;
        }
        if interval::eval_bool(&clause.expr, &env) != Some(true) {
            rules.report(
                "E0512",
                "postcondition `ensures` is not provably true at this return".to_owned(),
                span,
                "establish the postcondition before returning or add a `requires` invariant",
            );
        }
    }
}

pub(super) fn comparison_parts<'a>(
    expr: &'a Expr,
    env: &Env,
) -> Option<(String, BinaryOp, &'a Expr)> {
    let ExprKind::Binary { op, left, right } = &expr.kind else {
        return None;
    };
    if !matches!(
        op,
        BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
            | BinaryOp::Equal
    ) {
        return None;
    }
    let ExprKind::Identifier(name) = &left.kind else {
        return None;
    };
    interval::eval_expr(right, env)?;
    Some((name.clone(), *op, right))
}

pub(super) fn refine(current: Interval, op: BinaryOp, other: &Interval) -> Interval {
    let mut next = current;
    match op {
        BinaryOp::Less => {
            if let Some(bound) = add_const(&other.hi, -1) {
                next.hi = min_hi(&next.hi, &bound);
            }
        }
        BinaryOp::LessEqual => next.hi = min_hi(&next.hi, &other.hi),
        BinaryOp::Greater => {
            if let Some(bound) = add_const(&other.lo, 1) {
                next.lo = max_lo(&next.lo, &bound);
            }
        }
        BinaryOp::GreaterEqual => next.lo = max_lo(&next.lo, &other.lo),
        BinaryOp::Equal => next = next.intersect(other),
        _ => {}
    }
    next
}

pub(super) fn refine_condition(expr: &Expr, env: &mut Env, positive: bool) {
    let ExprKind::Binary { op, left, right } = &expr.kind else {
        return;
    };
    let op = if positive { *op } else { negate(*op) };
    if let (ExprKind::Identifier(left_name), ExprKind::Identifier(right_name)) =
        (&left.kind, &right.kind)
    {
        if let (Some(left_i), Some(right_i)) =
            (env.get(left_name).cloned(), env.get(right_name).cloned())
        {
            env.insert(left_name.clone(), refine(left_i.clone(), op, &right_i));
            env.insert(right_name.clone(), refine(right_i, flip(op), &left_i));
        }
        return;
    }
    if let ExprKind::Identifier(name) = &left.kind
        && let Some(right_interval) = interval::eval_expr(right, env)
        && let Some(current) = env.get(name).cloned()
    {
        env.insert(name.clone(), refine(current, op, &right_interval));
    } else if let ExprKind::Identifier(name) = &right.kind
        && let Some(left_interval) = interval::eval_expr(left, env)
        && let Some(current) = env.get(name).cloned()
    {
        env.insert(name.clone(), refine(current, flip(op), &left_interval));
    }
}

pub(super) const fn flip(op: BinaryOp) -> BinaryOp {
    match op {
        BinaryOp::Less => BinaryOp::Greater,
        BinaryOp::LessEqual => BinaryOp::GreaterEqual,
        BinaryOp::Greater => BinaryOp::Less,
        BinaryOp::GreaterEqual => BinaryOp::LessEqual,
        other => other,
    }
}

pub(super) const fn negate(op: BinaryOp) -> BinaryOp {
    match op {
        BinaryOp::Equal => BinaryOp::NotEqual,
        BinaryOp::NotEqual => BinaryOp::Equal,
        BinaryOp::Less => BinaryOp::GreaterEqual,
        BinaryOp::LessEqual => BinaryOp::Greater,
        BinaryOp::Greater => BinaryOp::LessEqual,
        BinaryOp::GreaterEqual => BinaryOp::Less,
        other => other,
    }
}
