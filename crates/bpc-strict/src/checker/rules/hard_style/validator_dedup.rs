use super::super::extended::walk;
use super::struct_repeat::fingerprint;
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, FunctionItem, UnaryOp};
use std::collections::{BTreeMap, BTreeSet};

struct Validator {
    name: String,
    predicates: BTreeSet<String>,
}

fn negated_fingerprint(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Unary {
            op: UnaryOp::Not,
            operand,
        } => Some(fingerprint(operand)),
        ExprKind::Binary { op, left, right } => {
            let inverse = match op {
                BinaryOp::Equal => BinaryOp::NotEqual,
                BinaryOp::NotEqual => BinaryOp::Equal,
                BinaryOp::Less => BinaryOp::GreaterEqual,
                BinaryOp::LessEqual => BinaryOp::Greater,
                BinaryOp::Greater => BinaryOp::LessEqual,
                BinaryOp::GreaterEqual => BinaryOp::Less,
                _ => return None,
            };
            let synthetic = Expr::new(
                ExprKind::Binary {
                    op: inverse,
                    left: left.clone(),
                    right: right.clone(),
                },
                expr.span,
            );
            Some(fingerprint(&synthetic))
        }
        ExprKind::Paren(inner) => negated_fingerprint(inner),
        _ => None,
    }
}

fn is_predicate(function: &FunctionItem) -> bool {
    function.name.ends_with("_is_valid") && function.return_type.render() == "bool"
}

fn validators(functions: &[FunctionItem]) -> Vec<Validator> {
    let mut result = Vec::new();
    for function in functions {
        if !is_predicate(function) {
            continue;
        }
        let mut predicates = BTreeSet::new();
        walk::visit_block(&function.body, &mut |expr| {
            if let ExprKind::Return(Some(value)) = &expr.kind {
                let value = match &value.kind {
                    ExprKind::Paren(inner) => inner.as_ref(),
                    _ => value.as_ref(),
                };
                match &value.kind {
                    ExprKind::Binary { op, left, right } => {
                        predicates.insert(fingerprint(&Expr::new(
                            ExprKind::Binary {
                                op: *op,
                                left: left.clone(),
                                right: right.clone(),
                            },
                            value.span,
                        )));
                    }
                    ExprKind::Identifier(name) if name == "true" => {}
                    _ => {}
                }
            }
        });
        if !predicates.is_empty() {
            result.push(Validator {
                name: function.name.clone(),
                predicates,
            });
        }
    }
    result
}

fn condition_branches(expr: &Expr) -> Vec<&Expr> {
    match &expr.kind {
        ExprKind::Binary {
            op: BinaryOp::LogicalOr,
            left,
            right,
        } => {
            let mut branches = condition_branches(left);
            branches.extend(condition_branches(right));
            branches
        }
        ExprKind::Paren(inner) => condition_branches(inner),
        _ => vec![expr],
    }
}

fn calls(expr: &Expr, name: &str) -> bool {
    match &expr.kind {
        ExprKind::Call { callee, .. } => {
            matches!(&callee.kind, ExprKind::Identifier(callee_name) if callee_name == name)
        }
        _ => false,
    }
}

fn conditions(function: &FunctionItem) -> Vec<Expr> {
    let mut found = Vec::new();
    walk::visit_block(&function.body, &mut |expr| {
        if let ExprKind::If { condition, .. } = &expr.kind {
            found.push(condition.as_ref().clone());
        }
    });
    found
}

fn function_calls(function: &FunctionItem, name: &str) -> bool {
    let mut found = false;
    walk::visit_block(&function.body, &mut |expr| {
        found = found || calls(expr, name);
    });
    found
}

fn mark_matches(branches: &[&Expr], validator: &Validator, matches: &mut BTreeMap<usize, String>) {
    for (index, branch) in branches.iter().enumerate() {
        let positive = fingerprint(branch);
        let negative = negated_fingerprint(branch);
        let hit = validator.predicates.contains(&positive)
            || negative
                .as_ref()
                .is_some_and(|value| validator.predicates.contains(value));
        if hit {
            matches
                .entry(index)
                .or_insert_with(|| validator.name.clone());
        }
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let mut functions = Vec::new();
    each_function(ctx.program, &mut |function, _| {
        functions.push(function.clone());
    });
    let validators = validators(&functions);
    if validators.is_empty() {
        return;
    }
    for function in &functions {
        if is_predicate(function) {
            continue;
        }
        for condition in conditions(function) {
            let branches = condition_branches(&condition);
            let mut matches = BTreeMap::new();
            for validator in &validators {
                if function.name == validator.name || function_calls(function, &validator.name) {
                    continue;
                }
                mark_matches(&branches, validator, &mut matches);
            }
            if let Some((_, validator)) = matches.iter().next() {
                let help = format!("replace the repeated checks with a call to `{validator}(...)`");
                push(
                    ctx,
                    out,
                    "E0572",
                    format!(
                        "condition duplicates the predicate of `{validator}`; call the validator instead"
                    ),
                    condition.span,
                    &help,
                );
            }
        }
    }
}
