use crate::SynthError;
use crate::ast::render_type;
use crate::proof::{Interval, apply_requirement};
use bpc_parser::ast::{ConstExpr, ContractKind, Expr, FunctionItem, TypeExpr};
use std::collections::BTreeMap;

const VERIFY_WINDOW: i128 = 1_000_000;

pub fn verify_program_text(source: &str) -> Result<(), SynthError> {
    let program = bpc_parser::parse_program(source, "synth.bplus")
        .map_err(|error| SynthError::new(format!("parse failed: {error}")))?;
    let resolution = bpc_resolver::resolve_program(&program, "synth.bplus")
        .map_err(|error| SynthError::new(format!("resolve failed: {error}")))?;
    let checked = bpc_typecheck::check_program(&program, &resolution, "synth.bplus")
        .map_err(|error| SynthError::new(format!("type check failed: {error}")))?;
    bpc_strict::check_strict(&program, &resolution, &checked, "synth.bplus")
        .map_err(|error| SynthError::new(format!("strict check failed: {error}")))
}

#[must_use]
pub fn deduction_source(
    params: &[crate::AxiomParam],
    requires: &[Expr],
    ensures: &Expr,
    body: &Expr,
) -> String {
    let bounded = bounded_param_types(params, requires);
    let params_text: Vec<String> = params
        .iter()
        .zip(bounded.iter())
        .map(|(param, ty)| format!("{}: {}", param.name, render_type(ty)))
        .collect();
    let mut clauses = String::new();
    for clause in requires {
        clauses.push_str(" requires(");
        clauses.push_str(&crate::render_expr(clause));
        clauses.push(')');
    }
    clauses.push_str(" ensures(");
    clauses.push_str(&crate::render_expr(ensures));
    clauses.push(')');
    format!(
        "fn __synth_deduced({}) -> i64{} {{\n    return {}\n}}\n",
        params_text.join(", "),
        clauses,
        crate::render_expr(body)
    )
}

fn bounded_param_types(params: &[crate::AxiomParam], requires: &[Expr]) -> Vec<TypeExpr> {
    let mut env = BTreeMap::new();
    for param in params {
        env.insert(param.name.clone(), Interval::full());
    }
    for clause in requires {
        apply_requirement(clause, &mut env);
    }
    params
        .iter()
        .map(|param| {
            if !matches!(&param.ty, TypeExpr::Named(name) if name == "i64") {
                return param.ty.clone();
            }
            let interval = env.get(&param.name).copied().unwrap_or_else(Interval::full);
            let lo = interval.lo.max(-VERIFY_WINDOW);
            let hi = interval.hi.min(VERIFY_WINDOW);
            if lo > hi {
                return param.ty.clone();
            }
            TypeExpr::Range {
                base: "i64".to_owned(),
                lo: ConstExpr::Const(lo),
                hi: ConstExpr::Const(hi + 1),
            }
        })
        .collect()
}

pub fn verify_deduction(
    params: &[crate::AxiomParam],
    requires: &[Expr],
    ensures: &Expr,
    body: &Expr,
) -> Result<(), SynthError> {
    let source = deduction_source(params, requires, ensures, body);
    verify_program_text(&source)
}

#[must_use]
pub fn function_contracts(function: &FunctionItem) -> (Vec<Expr>, Vec<Expr>) {
    let mut requires = Vec::new();
    let mut ensures = Vec::new();
    for clause in &function.clauses {
        match clause.kind {
            ContractKind::Requires => requires.push(clause.expr.clone()),
            ContractKind::Ensures => ensures.push(clause.expr.clone()),
            ContractKind::Decreases => {}
        }
    }
    (requires, ensures)
}
