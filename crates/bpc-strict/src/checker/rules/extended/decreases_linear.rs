use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal, UnaryOp};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Form = BTreeMap<String, i128>;

pub(super) fn linear_form(expr: &Expr, vars: &BTreeSet<String>) -> Option<Form> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            let value = text.replace('_', "").parse::<i128>().ok()?;
            let mut form = Form::new();
            form.insert(String::new(), value);
            Some(form)
        }
        ExprKind::Identifier(name) => {
            if !vars.contains(name) {
                return None;
            }
            let mut form = Form::new();
            form.insert(name.clone(), 1);
            Some(form)
        }
        ExprKind::Paren(inner) => linear_form(inner, vars),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => {
            let inner = linear_form(operand, vars)?;
            Some(
                inner
                    .into_iter()
                    .map(|(key, value)| (key, -value))
                    .collect(),
            )
        }
        ExprKind::Binary { op, left, right } => {
            let left_form = linear_form(left, vars)?;
            let right_form = linear_form(right, vars)?;
            match op {
                BinaryOp::Add => Some(add_forms(&left_form, &right_form, 1)),
                BinaryOp::Subtract => Some(add_forms(&left_form, &right_form, -1)),
                BinaryOp::Multiply => {
                    let (form, constant) = split_constant(&left_form, &right_form)?;
                    Some(
                        form.into_iter()
                            .map(|(key, value)| (key, value.saturating_mul(constant)))
                            .collect(),
                    )
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn add_forms(left: &Form, right: &Form, sign: i128) -> Form {
    let mut out = left.clone();
    for (key, value) in right {
        let entry = out.entry(key.clone()).or_insert(0);
        *entry = entry.saturating_add(value.saturating_mul(sign));
    }
    out.retain(|_, value| *value != 0);
    out
}

fn split_constant(left: &Form, right: &Form) -> Option<(Form, i128)> {
    let left_const = left.get("").copied().unwrap_or(0);
    let right_const = right.get("").copied().unwrap_or(0);
    if left.keys().all(String::is_empty) {
        return Some((strip_const(right), left_const));
    }
    if right.keys().all(String::is_empty) {
        return Some((strip_const(left), right_const));
    }
    None
}

fn strip_const(form: &Form) -> Form {
    form.iter()
        .filter(|(key, _)| !key.is_empty())
        .map(|(key, value)| (key.clone(), *value))
        .collect()
}
