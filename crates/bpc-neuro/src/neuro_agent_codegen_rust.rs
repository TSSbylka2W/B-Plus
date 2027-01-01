use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::{
    classify_arms, compare_op, const_value, constant_parts, default_literal_rust, numeric_type,
    scalar_params, task_lower,
};
use crate::neuro_agent_plan::{TaskIntent, TaskPlan};
fn const_type(plan: &TaskPlan, name: &str) -> String {
    if name.starts_with("LENGTH") {
        "usize".to_owned()
    } else {
        numeric_type(plan)
    }
}
fn top_consts(plan: &TaskPlan) -> Vec<String> {
    constant_parts(plan)
        .into_iter()
        .map(|(name, value)| format!("const {name}: {} = {value};", const_type(plan, &name)))
        .collect()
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
    crate::neuro_agent_codegen_common::assemble(task, &top_consts(plan), &[expr])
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
        format!("let partial: {ty} = {partial};"),
        format!("partial {op} {suffix}"),
    ];
    crate::neuro_agent_codegen_common::assemble(task, &top_consts(plan), &body)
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
    crate::neuro_agent_codegen_common::assemble(task, &[], &[cond])
}
fn classify_source(task: &AgentTask, plan: &TaskPlan) -> String {
    let (arms, fallback) = classify_arms(plan);
    let mut body = Vec::new();
    for (condition, result) in &arms {
        body.push(format!("if {condition} {{"));
        body.push(format!("    return {result};"));
        body.push("}".to_owned());
    }
    body.push(fallback);
    crate::neuro_agent_codegen_common::assemble(task, &top_consts(plan), &body)
}
fn classify_match_source(task: &AgentTask, plan: &TaskPlan) -> String {
    let (arms, fallback) = classify_arms(plan);
    let mut body = vec![format!("match {} {{", plan.primary_param())];
    for (condition, result) in &arms {
        body.push(format!("    _ if {condition} => {result},"));
    }
    body.push(format!("    _ => {fallback}"));
    body.push("}".to_owned());
    crate::neuro_agent_codegen_common::assemble(task, &top_consts(plan), &body)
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
        format!("    return {low};"),
        "}".to_owned(),
        format!("if {primary} < {low} {{"),
        format!("    return {low};"),
        "}".to_owned(),
        format!("if {primary} > {high} {{"),
        format!("    return {high};"),
        "}".to_owned(),
        primary.to_owned(),
    ];
    crate::neuro_agent_codegen_common::assemble(task, &top_consts(plan), &body)
}
fn clamp_match_source(task: &AgentTask, plan: &TaskPlan) -> String {
    let primary = plan.primary_param();
    let (low, high) = clamp_bounds(plan);
    let ty = numeric_type(plan);
    let body = vec![
        format!("if {low} > {high} {{"),
        format!("    return {low};"),
        "}".to_owned(),
        format!("let bounded: {ty} = match {primary} {{"),
        format!("    _ if {primary} < {low} => {low},"),
        format!("    _ if {primary} > {high} => {high},"),
        format!("    _ => {primary},"),
        "};".to_owned(),
        "bounded".to_owned(),
    ];
    crate::neuro_agent_codegen_common::assemble(task, &top_consts(plan), &body)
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
        format!("    return {second};"),
        "}".to_owned(),
        first.to_owned(),
    ];
    crate::neuro_agent_codegen_common::assemble(task, &[], &body)
}
fn absolute_source(task: &AgentTask, plan: &TaskPlan) -> String {
    let primary = plan.primary_param();
    let body = vec![
        format!("if {primary} < 0 {{"),
        format!("    return -{primary};"),
        "}".to_owned(),
        primary.to_owned(),
    ];
    crate::neuro_agent_codegen_common::assemble(task, &[], &body)
}
fn array_loop_source(task: &AgentTask, plan: &TaskPlan, name: &str, _ty: &str) -> String {
    let total_type = numeric_type(plan);
    let mut item_expr = "*item".to_owned();
    for extra in scalar_params(plan) {
        item_expr.push_str(" + ");
        item_expr.push_str(extra);
    }
    let header = if const_value(plan, "LENGTH_0").is_some() {
        format!("for item in {name}.iter().take(LENGTH_0) {{")
    } else {
        format!("for item in {name}.iter() {{")
    };
    let body = vec![
        format!("let mut total: {total_type} = 0;"),
        header,
        format!("    total += {item_expr};"),
        "}".to_owned(),
        "total".to_owned(),
    ];
    crate::neuro_agent_codegen_common::assemble(task, &top_consts(plan), &body)
}
fn scalar_loop_source(task: &AgentTask, plan: &TaskPlan) -> String {
    let total_type = numeric_type(plan);
    let names = scalar_params(plan);
    let bound = if plan.loop_bound.is_empty() {
        "4".to_owned()
    } else {
        plan.loop_bound.clone()
    };
    let mut terms = vec!["index".to_owned()];
    for name in &names {
        if bound != *name {
            terms.push((*name).to_owned());
        }
    }
    let item = terms.join(" + ");
    let body = vec![
        format!("let mut total: {total_type} = 0;"),
        format!("for index in 0..{bound} {{"),
        format!("    total += {item};"),
        "}".to_owned(),
        "total".to_owned(),
    ];
    crate::neuro_agent_codegen_common::assemble(task, &top_consts(plan), &body)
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
        "    return 0;".to_owned(),
        "}".to_owned(),
        format!("let mut total: {total_type} = 0;"),
        format!("for index in 0..{bound} {{"),
        "    total += index + 1;".to_owned(),
        "}".to_owned(),
        "total".to_owned(),
    ];
    crate::neuro_agent_codegen_common::assemble(task, &top_consts(plan), &body)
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
        return crate::neuro_agent_codegen_common::assemble(task, &[], &[]);
    }
    let literal = default_literal_rust(&plan.return_type);
    crate::neuro_agent_codegen_common::assemble(task, &[], &[literal])
}
fn generic_source(task: &AgentTask, plan: &TaskPlan) -> String {
    if plan.return_type.trim() == "bool" {
        return compare_source(task, plan, true);
    }
    if scalar_params(plan).is_empty() && plan.has_return() {
        return empty_source(task, plan);
    }
    linear_source(task, plan, "+", "0")
}
fn primary_source(task: &AgentTask, plan: &TaskPlan) -> String {
    match plan.intent {
        TaskIntent::Add => linear_source(task, plan, "+", "0"),
        TaskIntent::Subtract => linear_source(task, plan, "-", "0"),
        TaskIntent::Multiply => linear_source(task, plan, "*", "1"),
        TaskIntent::CompareEqual => compare_source(task, plan, true),
        TaskIntent::CompareOrder => compare_source(task, plan, false),
        TaskIntent::Classify => classify_source(task, plan),
        TaskIntent::Clamp => clamp_source(task, plan),
        TaskIntent::Max => extreme_source(task, plan, true),
        TaskIntent::Min => extreme_source(task, plan, false),
        TaskIntent::Absolute => absolute_source(task, plan),
        TaskIntent::SumLoop => sum_loop_source(task, plan),
        TaskIntent::Reset | TaskIntent::Noop => empty_source(task, plan),
        TaskIntent::Generic => generic_source(task, plan),
    }
}
pub fn candidates(task: &AgentTask, plan: &TaskPlan) -> Vec<String> {
    if crate::neuro_agent_calculator::is_calculator_request(&task_lower(task)) {
        return vec![crate::neuro_agent_calculator::rust_calculator_source()];
    }
    let primary = primary_source(task, plan);
    let mut out = vec![primary.clone()];
    let alternate = match plan.intent {
        TaskIntent::Classify => classify_match_source(task, plan),
        TaskIntent::Clamp => clamp_match_source(task, plan),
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
