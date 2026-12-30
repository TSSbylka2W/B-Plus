use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::{
    array_length, assemble, classify_arms, compare_op, const_value, constant_parts,
    numeric_type, scalar_params, task_lower,
};
use crate::neuro_agent_plan::{TaskIntent, TaskPlan};
fn top_consts(plan: &TaskPlan) -> Vec<String> {
    let ty = numeric_type(plan);
    constant_parts(plan).into_iter().map(|(name, value)| format!("const {name}: {ty} = {value}")).collect()
}
fn linear_operands<'a>(plan: &'a TaskPlan, names: &[&'a str]) -> Vec<String> {
    let mut operands: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    for (name, _) in constant_parts(plan) {
        operands.push(name);
    }
    operands
}
fn linear_expr(operands: &[String], op: &str, fallback: &str) -> String {
    match operands {
        [] => fallback.to_owned(),
        [only] => match op {
            "-" => format!("0 - {only}"),
            _ => only.clone(),
        },
        _ => operands.join(&format!(" {op} ")),
    }
}
fn linear_source(task: &AgentTask, plan: &TaskPlan, op: &str, fallback: &str) -> String {
    let names = scalar_params(plan);
    let operands = linear_operands(plan, &names);
    let expr = linear_expr(&operands, op, fallback);
    let body = vec![format!("return {expr}")];
    assemble(task, &top_consts(plan), &body)
}
fn linear_multiline(task: &AgentTask, plan: &TaskPlan, op: &str) -> String {
    let names = scalar_params(plan);
    let operands = linear_operands(plan, &names);
    if operands.len() <= 2 {
        return String::new();
    }
    let ty = numeric_type(plan);
    let partial = operands
        .get(..2)
        .map_or_else(String::new, |items| items.join(&format!(" {op} ")));
    let rest = operands.get(2..).unwrap_or(&[]);
    let suffix = rest.join(&format!(" {op} "));
    let body = vec![
        format!("let partial: {ty} = {partial}"),
        format!("return partial {op} {suffix}"),
    ];
    assemble(task, &top_consts(plan), &body)
}
fn compare_source(task: &AgentTask, plan: &TaskPlan, equality: bool) -> String {
    let names = scalar_params(plan);
    let cond = if equality {
        match names.as_slice() {
            [] => "true".to_owned(),
            [only] => format!("{only} == 0"),
            [first, second, ..] => format!("{first} == {second}"),
        }
    } else {
        let op = compare_op(&task_lower(task));
        match names.as_slice() {
            [] => "false".to_owned(),
            [only] => format!("{only} {op} 0"),
            [first, second, ..] => format!("{first} {op} {second}"),
        }
    };
    let body = if !equality && plan.requires.require_branch {
        vec![
            format!("if {cond} {{"),
            "    return true".to_owned(),
            "}".to_owned(),
            "return false".to_owned(),
        ]
    } else {
        vec![format!("return {cond}")]
    };
    assemble(task, &[], &body)
}
fn classify_source(task: &AgentTask, plan: &TaskPlan, use_when: bool) -> String {
    let (arms, fallback) = classify_arms(plan);
    let mut body = Vec::new();
    if use_when {
        body.push("return when {".to_owned());
        for (condition, result) in &arms {
            body.push(format!("    {condition} => {result},"));
        }
        body.push(format!("    _ => {fallback}"));
        body.push("}".to_owned());
    } else {
        for (condition, result) in &arms {
            body.push(format!("if {condition} {{"));
            body.push(format!("    return {result}"));
            body.push("}".to_owned());
        }
        body.push(format!("return {fallback}"));
    }
    assemble(task, &top_consts(plan), &body)
}
fn clamp_bounds(plan: &TaskPlan) -> (String, String) {
    let low = if plan.low_expr.trim().is_empty() {
        "MIN_VALUE".to_owned()
    } else {
        plan.low_expr.clone()
    };
    let high = if plan.high_expr.trim().is_empty() {
        "MAX_VALUE".to_owned()
    } else {
        plan.high_expr.clone()
    };
    (low, high)
}
fn clamp_source(task: &AgentTask, plan: &TaskPlan) -> String {
    let primary = plan.primary_param();
    let (low, high) = clamp_bounds(plan);
    let body = vec![
        format!("if {low} > {high} {{"),
        format!("    return {low}"),
        "}".to_owned(),
        format!("if {primary} < {low} {{"),
        format!("    return {low}"),
        "}".to_owned(),
        format!("if {primary} > {high} {{"),
        format!("    return {high}"),
        "}".to_owned(),
        format!("return {primary}"),
    ];
    assemble(task, &top_consts(plan), &body)
}
fn clamp_when_source(task: &AgentTask, plan: &TaskPlan) -> String {
    let primary = plan.primary_param();
    let (low, high) = clamp_bounds(plan);
    let body = vec![
        "return when {".to_owned(),
        format!("    {low} > {high} => {low},"),
        format!("    {primary} < {low} => {low},"),
        format!("    {primary} > {high} => {high},"),
        format!("    _ => {primary}"),
        "}".to_owned(),
    ];
    assemble(task, &top_consts(plan), &body)
}
fn extreme_source(task: &AgentTask, plan: &TaskPlan, maximum: bool) -> String {
    let names = scalar_params(plan);
    let (first, second) = match names.as_slice() {
        [] => ("0", "0"),
        [only] => (*only, "0"),
        [left, right, ..] => (*left, *right),
    };
    let condition = if maximum {
        format!("{second} > {first}")
    } else {
        format!("{second} < {first}")
    };
    let body = vec![
        format!("if {condition} {{"),
        format!("    return {second}"),
        "}".to_owned(),
        format!("return {first}"),
    ];
    assemble(task, &[], &body)
}
fn absolute_source(task: &AgentTask, plan: &TaskPlan) -> String {
    let primary = plan.primary_param();
    let body = vec![
        format!("if {primary} < 0 {{"),
        format!("    return 0 - {primary}"),
        "}".to_owned(),
        format!("return {primary}"),
    ];
    assemble(task, &[], &body)
}
fn array_loop_source(task: &AgentTask, plan: &TaskPlan, name: &str, ty: &str) -> String {
    let total_type = numeric_type(plan);
    let bound = if const_value(plan, "LENGTH_0").is_some() {
        "LENGTH_0".to_owned()
    } else if ty.trim().starts_with("[]") {
        format!("len({name})")
    } else {
        array_length(ty).to_string()
    };
    let mut terms = vec![format!("{name}[index]")];
    for extra in scalar_params(plan) {
        terms.push(extra.to_owned());
    }
    let item = terms.join(" + ");
    let body = vec![
        format!("var total: {total_type} = 0"),
        format!("for index in 0..{bound} {{"),
        format!("    total += {item}"),
        "}".to_owned(),
        "return total".to_owned(),
    ];
    assemble(task, &top_consts(plan), &body)
}
fn scalar_loop_source(task: &AgentTask, plan: &TaskPlan) -> String {
    let total_type = numeric_type(plan);
    let names = scalar_params(plan);
    let bound = if plan.loop_bound.is_empty() {
        "4".to_owned()
    } else {
        plan.loop_bound.clone()
    };
    let primary = names.first().copied().unwrap_or("");
    let mut terms = vec!["index".to_owned()];
    for name in &names {
        if bound != *name {
            terms.push((*name).to_owned());
        }
    }
    if bound == primary && names.len() > 1 {
        for name in names.iter().skip(1) {
            if !terms.iter().any(|item| item == name) {
                terms.push((*name).to_owned());
            }
        }
    }
    let item = terms.join(" + ");
    let body = vec![
        format!("var total: {total_type} = 0"),
        format!("for index in 0..{bound} {{"),
        format!("    total += {item}"),
        "}".to_owned(),
        "return total".to_owned(),
    ];
    assemble(task, &top_consts(plan), &body)
}
fn progression_sum_source(task: &AgentTask, plan: &TaskPlan) -> String {
    let total_type = numeric_type(plan);
    let param = plan.primary_param();
    let bound = if plan.loop_bound.is_empty() {
        param
    } else {
        plan.loop_bound.as_str()
    };
    let body = vec![
        format!("if {param} <= 0 {{"),
        "    return 0".to_owned(),
        "}".to_owned(),
        format!("var total: {total_type} = 0"),
        format!("for index in 0..{bound} {{"),
        "    total += index + 1".to_owned(),
        "}".to_owned(),
        "return total".to_owned(),
    ];
    assemble(task, &top_consts(plan), &body)
}
fn sum_loop_source(task: &AgentTask, plan: &TaskPlan) -> String {
    if let Some((name, ty)) = plan.array_param() {
        return array_loop_source(task, plan, name, ty);
    }
    if const_value(plan, "ROUNDS_0").is_none() && scalar_params(plan).len() == 1 {
        return progression_sum_source(task, plan);
    }
    scalar_loop_source(task, plan)
}
fn empty_source(task: &AgentTask, plan: &TaskPlan) -> String {
    if !plan.has_return() {
        return assemble(task, &[], &[]);
    }
    let literal = crate::neuro_agent_codegen_common::default_literal(&plan.return_type);
    assemble(task, &[], &[format!("return {literal}")])
}
fn primary_source(task: &AgentTask, plan: &TaskPlan) -> String {
    match plan.intent {
        TaskIntent::Add | TaskIntent::Generic => linear_source(task, plan, "+", "0"),
        TaskIntent::Subtract => linear_source(task, plan, "-", "0"),
        TaskIntent::Multiply => linear_source(task, plan, "*", "1"),
        TaskIntent::CompareEqual => compare_source(task, plan, true),
        TaskIntent::CompareOrder => compare_source(task, plan, false),
        TaskIntent::Classify => classify_source(task, plan, false),
        TaskIntent::Clamp => clamp_source(task, plan),
        TaskIntent::Max => extreme_source(task, plan, true),
        TaskIntent::Min => extreme_source(task, plan, false),
        TaskIntent::Absolute => absolute_source(task, plan),
        TaskIntent::SumLoop => sum_loop_source(task, plan),
        TaskIntent::Reset | TaskIntent::Noop => empty_source(task, plan),
    }
}
pub fn candidates(task: &AgentTask, plan: &TaskPlan) -> Vec<String> {
    if crate::neuro_agent_calculator::is_calculator_request(&task_lower(task)) {
        return vec![crate::neuro_agent_calculator::bplus_calculator_source()];
    }
    let primary = primary_source(task, plan);
    let mut out = vec![primary.clone()];
    let alternate = match plan.intent {
        TaskIntent::Classify => classify_source(task, plan, true),
        TaskIntent::Clamp => clamp_when_source(task, plan),
        TaskIntent::Add => linear_multiline(task, plan, "+"),
        TaskIntent::Subtract => linear_multiline(task, plan, "-"),
        TaskIntent::Multiply => linear_multiline(task, plan, "*"),
        _ => String::new(),
    };
    if !alternate.is_empty() && alternate != primary {
        out.push(alternate);
    }
    out
}
