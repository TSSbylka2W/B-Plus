use crate::error::CliError;
use bpc_parser::ast::TypeExpr;
use bpc_synth::{AxiomDb, AxiomParam};
use std::fmt::Write;

pub fn run_axioms(path: &str, output: Option<&str>) -> Result<String, CliError> {
    let source = std::fs::read_to_string(path)
        .map_err(|error| CliError::io(format!("cannot read `{path}`: {error}")))?;
    let db = AxiomDb::collect_source(&source, path).map_err(|error| synth_error(&error))?;
    let target = output.unwrap_or(".bpc-axioms");
    db.write(target).map_err(|error| synth_error(&error))?;
    Ok(format!("axioms: {} -> {target}\n", db.len()))
}

pub fn run_deduce(
    path: &str,
    goal: &str,
    params: &[String],
    requires: &[String],
    substitute: Option<&str>,
    output: Option<&str>,
) -> Result<String, CliError> {
    let source = std::fs::read_to_string(path)
        .map_err(|error| CliError::io(format!("cannot read `{path}`: {error}")))?;
    let db = AxiomDb::collect_source(&source, path).map_err(|error| synth_error(&error))?;
    let mut parsed_params = Vec::new();
    for param in params {
        let Some((name, ty_text)) = param.split_once(':') else {
            return Err(CliError::usage(format!(
                "invalid `--param` value `{param}` (expected `name:type`)"
            )));
        };
        let ty = TypeExpr::parse_text(ty_text.trim())
            .ok_or_else(|| CliError::usage(format!("invalid parameter type `{ty_text}`")))?;
        parsed_params.push(AxiomParam {
            name: name.trim().to_owned(),
            ty,
        });
    }
    let goal_expr = bpc_synth::parse_expr_text(goal)
        .ok_or_else(|| CliError::usage(format!("invalid goal expression `{goal}`")))?;
    let mut requires_exprs = Vec::new();
    for requirement in requires {
        let expr = bpc_synth::parse_expr_text(requirement).ok_or_else(|| {
            CliError::usage(format!("invalid requirement expression `{requirement}`"))
        })?;
        requires_exprs.push(expr);
    }
    let deduction = bpc_synth::deduce(&db, &parsed_params, &requires_exprs, &goal_expr)
        .ok_or_else(|| CliError::Runtime("no deduction found for the target ensures".to_owned()))?;
    let mut report = String::new();
    let _ = writeln!(report, "term: {}", bpc_synth::render_expr(&deduction.term));
    let _ = writeln!(report, "body: {}", bpc_synth::render_expr(&deduction.body));
    let _ = writeln!(report, "cost: {}", deduction.cost);
    for step in &deduction.steps {
        let args: Vec<String> = step.args.iter().map(bpc_synth::render_expr).collect();
        let _ = writeln!(report, "step: {}({})", step.axiom, args.join(", "));
    }
    let Some(callee) = substitute else {
        if let Some(target) = output {
            write_output(target, &report)?;
        }
        return Ok(report);
    };
    let names: Vec<String> = parsed_params
        .iter()
        .map(|param| param.name.clone())
        .collect();
    let (rewritten, count) =
        bpc_synth::substitute_source_call_site(&source, callee, &deduction.body, &names)
            .map_err(|error| synth_error(&error))?;
    if count == 0 {
        return Err(CliError::Runtime(format!(
            "no call sites of `{callee}` matched {} parameter(s)",
            names.len()
        )));
    }
    bpc_synth::verify_program_text(&rewritten).map_err(|error| {
        CliError::Runtime(format!("substituted program failed verification: {error}"))
    })?;
    if let Some(target) = output {
        write_output(target, &rewritten)?;
        return Ok(format!(
            "substituted: {count} call(s) of `{callee}` -> {target}\n"
        ));
    }
    Ok(rewritten)
}

fn write_output(target: &str, text: &str) -> Result<(), CliError> {
    std::fs::write(target, text.as_bytes())
        .map_err(|error| CliError::io(format!("cannot write `{target}`: {error}")))
}

fn synth_error(error: &bpc_synth::SynthError) -> CliError {
    CliError::Runtime(error.to_string())
}
