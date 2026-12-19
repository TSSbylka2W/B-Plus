use super::decreases_infer::infer_condition_forms;
use super::decreases_linear::{Form, linear_form};
use super::decreases_scan::{bounded_vars, collect_locals, collect_loops, collect_self_calls};
use super::walk;
use super::{Context, attribute_present};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    AssignOp, Block, ContractClause, ContractKind, Expr, ExprKind, FunctionItem, ItemKind,
};
use std::collections::BTreeSet;

pub(super) fn check_program(ctx: &Context<'_>, out: &mut Vec<bpc_diagnostics::Diagnostic>) {
    for item in ctx.program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        if attribute_present(&function.attributes, "total") {
            check_function(ctx, out, item.span, function);
        }
    }
}

fn check_function(
    ctx: &Context<'_>,
    out: &mut Vec<bpc_diagnostics::Diagnostic>,
    item_span: ByteSpan,
    function: &FunctionItem,
) {
    let mut vars = BTreeSet::new();
    for param in &function.params {
        vars.insert(param.name.clone());
    }
    let mut locals = Vec::new();
    collect_locals(&function.body, &mut locals);
    let bounded = bounded_vars(function, &function.body);
    for name in &locals {
        vars.insert(name.clone());
    }
    let mut loops: Vec<(ByteSpan, Option<&Expr>, &Block)> = Vec::new();
    collect_loops(&function.body, &mut loops);
    let mut calls: Vec<(ByteSpan, &[Expr])> = Vec::new();
    collect_self_calls(&function.body, &function.name, &mut calls);
    if loops.is_empty() && calls.is_empty() {
        return;
    }
    let measures: Vec<&ContractClause> = function
        .clauses
        .iter()
        .filter(|clause| clause.kind == ContractKind::Decreases)
        .collect();
    if measures.is_empty() && !calls.is_empty() {
        ctx.report(
            out,
            "E0511",
            format!(
                "total function `{}` has recursion but no `decreases` clause",
                function.name
            ),
            item_span,
            "add `decreases(expr)` proving each recursive call makes progress",
        );
        return;
    }
    let forms: Vec<(ByteSpan, Form)> = measures
        .iter()
        .filter_map(|clause| linear_form(&clause.expr, &vars).map(|form| (clause.span, form)))
        .collect();
    if !measures.is_empty() && forms.is_empty() {
        ctx.report(
            out,
            "E0511",
            format!(
                "`decreases` clause of `{}` is not a linear integer measure",
                function.name
            ),
            measures[0].span,
            "use a linear expression such as `n` or `n - i`",
        );
        return;
    }
    check_loops(ctx, out, function, &vars, &bounded, &forms, &loops);
    let param_vars: BTreeSet<String> = function
        .params
        .iter()
        .map(|param| param.name.clone())
        .collect();
    for (span, args) in calls {
        let proven = forms
            .iter()
            .any(|(_, form)| recursive_decreases(form, function, args, &param_vars));
        if !proven {
            ctx.report(
                out,
                "E0511",
                format!(
                    "recursive call in `{}` does not decrease its `decreases` measure",
                    function.name
                ),
                span,
                "pass a strictly smaller linear measure to the recursive call",
            );
        }
    }
}

fn check_loops(
    ctx: &Context<'_>,
    out: &mut Vec<bpc_diagnostics::Diagnostic>,
    function: &FunctionItem,
    vars: &BTreeSet<String>,
    bounded: &BTreeSet<String>,
    forms: &[(ByteSpan, Form)],
    loops: &[(ByteSpan, Option<&Expr>, &Block)],
) {
    for (span, condition, body) in loops {
        let inferred = condition
            .as_ref()
            .map_or_else(Vec::new, |expr| infer_condition_forms(expr, vars));
        let proven = forms
            .iter()
            .map(|(_, form)| form)
            .chain(inferred.iter())
            .any(|form| {
                loop_decreases(form, body, vars) && loop_bounded(*condition, bounded, form)
            });
        if !proven {
            ctx.report(
                out,
                "E0511",
                format!(
                    "cannot prove loop in `{}` decreases its `decreases` measure",
                    function.name
                ),
                *span,
                "update the measure variable toward its bound inside the loop",
            );
        }
    }
}

fn loop_decreases(form: &Form, body: &Block, vars: &BTreeSet<String>) -> bool {
    let mut assignments: Vec<(String, AssignOp, Expr)> = Vec::new();
    for statement in &body.statements {
        walk::visit_stmt(statement, &mut |expr| {
            if let ExprKind::Assign { target, op, value } = &expr.kind
                && let ExprKind::Identifier(name) = &target.kind
            {
                assignments.push((name.clone(), *op, value.as_ref().clone()));
            }
        });
    }
    let mut delta: i128 = 0;
    for (name, op, value) in &assignments {
        let Some(&coeff) = form.get(name) else {
            continue;
        };
        if coeff == 0 {
            continue;
        }
        let Some(value_form) = linear_form(value, vars) else {
            return false;
        };
        match op {
            AssignOp::Assign => {
                if value_form.keys().any(|key| !key.is_empty() && key != name) {
                    return false;
                }
                let current = value_form.get(name).copied().unwrap_or(0);
                let constant = value_form.get("").copied().unwrap_or(0);
                let change = constant.saturating_add(current - 1);
                delta = delta.saturating_add(coeff.saturating_mul(change));
            }
            AssignOp::AddAssign | AssignOp::SubtractAssign => {
                if value_form.keys().any(|key| !key.is_empty()) {
                    return false;
                }
                let constant = value_form.get("").copied().unwrap_or(0);
                let signed = if matches!(op, AssignOp::AddAssign) {
                    constant
                } else {
                    -constant
                };
                delta = delta.saturating_add(coeff.saturating_mul(signed));
            }
            _ => return false,
        }
    }
    delta <= -1
}

fn loop_bounded(condition: Option<&Expr>, bounded: &BTreeSet<String>, form: &Form) -> bool {
    let Some(condition) = condition else {
        return form
            .iter()
            .any(|(name, coeff)| *coeff > 0 && bounded.contains(name));
    };
    let mut mentioned = false;
    walk::visit_expr(condition, &mut |node| {
        if let ExprKind::Identifier(name) = &node.kind
            && form.get(name).is_some_and(|coeff| *coeff != 0)
        {
            mentioned = true;
        }
    });
    mentioned
}

fn recursive_decreases(
    form: &Form,
    function: &FunctionItem,
    args: &[Expr],
    vars: &BTreeSet<String>,
) -> bool {
    let mut delta_const: i128 = 0;
    for (position, param) in function.params.iter().enumerate() {
        let coeff = form.get(&param.name).copied().unwrap_or(0);
        if coeff == 0 {
            continue;
        }
        let Some(arg) = args.get(position) else {
            return false;
        };
        let Some(arg_form) = linear_form(arg, vars) else {
            return false;
        };
        for (name, value) in &arg_form {
            if name.is_empty() {
                delta_const = delta_const.saturating_add(coeff.saturating_mul(*value));
            } else if name == &param.name {
                delta_const = delta_const.saturating_add(coeff.saturating_mul(value - 1));
            } else if *value != 0 {
                return false;
            }
        }
        if !arg_form.contains_key(&param.name) {
            delta_const = delta_const.saturating_add(coeff.saturating_mul(-1));
        }
    }
    delta_const <= -1
}
