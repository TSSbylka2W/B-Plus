use super::decreases_linear::{Form, linear_form};
use bpc_parser::ast::{BinaryOp, Expr, ExprKind};
use std::collections::BTreeSet;

/// Infers loop measures from a `while` condition such as `i > 0` or `i < n`.
/// The returned forms are candidates: the caller still verifies that the loop
/// body strictly decreases each candidate.
pub(super) fn infer_condition_forms(condition: &Expr, vars: &BTreeSet<String>) -> Vec<Form> {
    let mut forms = Vec::new();
    collect_condition_forms(condition, vars, &mut forms);
    forms
}

fn collect_condition_forms(condition: &Expr, vars: &BTreeSet<String>, out: &mut Vec<Form>) {
    match &condition.kind {
        ExprKind::Paren(inner) => collect_condition_forms(inner, vars, out),
        ExprKind::Binary {
            op: BinaryOp::LogicalAnd | BinaryOp::LogicalOr,
            left,
            right,
        } => {
            collect_condition_forms(left, vars, out);
            collect_condition_forms(right, vars, out);
        }
        ExprKind::Binary { op, left, right } => {
            if let Some(form) = comparison_form(*op, left, right, vars) {
                push_unique(out, form);
            }
        }
        _ => {}
    }
}

fn comparison_form(
    op: BinaryOp,
    left: &Expr,
    right: &Expr,
    vars: &BTreeSet<String>,
) -> Option<Form> {
    let (left, right) = match op {
        BinaryOp::Less | BinaryOp::LessEqual => (left, right),
        BinaryOp::Greater | BinaryOp::GreaterEqual => (right, left),
        _ => return None,
    };
    // Measure is `right - left`: while `left < right`, it is positive, and a
    // loop moving `left` up or `right` down strictly decreases it.
    let right_form = linear_form(right, vars)?;
    let left_form = linear_form(left, vars)?;
    let mut form = right_form;
    for (name, value) in left_form {
        let entry = form.entry(name).or_insert(0);
        *entry = entry.saturating_sub(value);
    }
    form.retain(|_, value| *value != 0);
    if !form.keys().any(|key| !key.is_empty()) {
        return None;
    }
    Some(form)
}

fn push_unique(out: &mut Vec<Form>, form: Form) {
    if !out.contains(&form) {
        out.push(form);
    }
}
