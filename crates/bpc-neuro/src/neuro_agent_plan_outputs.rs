use crate::neuro_agent_plan_parts::{Analysis, Bounds, Flags};
use crate::neuro_agent_plan_text::{ConditionInput, condition_hints, edge_hints};
use crate::neuro_agent_plan_types::TaskIntent;
use crate::verify_pool_types::CodeLanguage;

fn push_condition(conditions: &mut Vec<String>, condition: String) {
    if !conditions.iter().any(|item| item == &condition) {
        conditions.push(condition);
    }
}

pub fn conditions(analysis: &Analysis<'_>, flags: &Flags, bounds: &Bounds) -> Vec<String> {
    let lower = analysis.combined_lower;
    let second = analysis
        .contract
        .params
        .get(1)
        .map_or("right_value", |(name, _)| name.as_str());
    let first = analysis
        .contract
        .params
        .first()
        .map_or("value_0", |(name, _)| name.as_str());
    let loop_hint = if flags.require_loop {
        Some(bounds.loop_bound.as_str())
    } else {
        None
    };
    let mut conditions = condition_hints(&ConditionInput {
        lower,
        params: &analysis.contract.params,
        threshold: analysis.threshold,
        threshold_explicit: analysis.threshold_explicit,
        bound_expr: &bounds.bound_expr,
        low_expr: &bounds.low_expr,
        high_expr: &bounds.high_expr,
        loop_expr: loop_hint,
    });
    if analysis.intent == TaskIntent::Max && analysis.contract.params.len() >= 2 {
        push_condition(&mut conditions, format!("if {second} > {first}"));
    }
    if analysis.intent == TaskIntent::Min && analysis.contract.params.len() >= 2 {
        push_condition(&mut conditions, format!("if {second} < {first}"));
    }
    if analysis.intent == TaskIntent::Clamp {
        push_condition(
            &mut conditions,
            format!("if {} > {}", bounds.low_expr, bounds.high_expr),
        );
        push_condition(
            &mut conditions,
            format!("if {first} < {}", bounds.low_expr),
        );
        push_condition(
            &mut conditions,
            format!("if {first} > {}", bounds.high_expr),
        );
    }
    if analysis.intent == TaskIntent::Classify && conditions.is_empty() {
        push_condition(&mut conditions, format!("if {first} < 0"));
        push_condition(&mut conditions, format!("if {first} == 0"));
        push_condition(
            &mut conditions,
            format!("if {first} < {}", bounds.bound_expr),
        );
    }
    if flags.require_loop && bounds.loop_bound.is_empty() {
        conditions.push("for index in 0..4".to_owned());
    }
    let progression = analysis.intent == TaskIntent::SumLoop
        && analysis.array.is_none()
        && !flags.require_const;
    if progression {
        let mut guarded = Vec::new();
        push_condition(&mut guarded, format!("if {first} <= 0"));
        if flags.require_loop {
            let bound = if bounds.loop_bound.is_empty() {
                "4"
            } else {
                bounds.loop_bound.as_str()
            };
            push_condition(&mut guarded, format!("for index in 0..{bound}"));
        }
        conditions = guarded;
    }
    conditions
}

pub fn constants(
    analysis: &Analysis<'_>,
    flags: &Flags,
    bounds: &Bounds,
    threshold_parameter: Option<&str>,
) -> Vec<String> {
    let mut constants = Vec::new();
    if analysis.intent == TaskIntent::Classify && threshold_parameter.is_none() {
        constants.push(format!("THRESHOLD_0={}", analysis.threshold));
    }
    if analysis.intent == TaskIntent::Clamp && bounds.low_expr == "MIN_VALUE" {
        constants.push(format!("MIN_VALUE={}", analysis.low));
        constants.push(format!("MAX_VALUE={}", analysis.high));
    }
    if flags.require_const && analysis.intent == TaskIntent::SumLoop {
        if analysis.array.is_some() {
            constants.push(format!("LENGTH_0={}", bounds.loop_const_value));
        } else {
            constants.push(format!("ROUNDS_0={}", bounds.loop_const_value));
        }
    }
    if constants.is_empty() && flags.require_const {
        constants.push("BASE_0=0".to_owned());
    }
    constants
}

pub fn entities(analysis: &Analysis<'_>) -> Vec<String> {
    let mut entities: Vec<String> = analysis
        .contract
        .params
        .iter()
        .map(|(name, ty)| format!("{name}: {ty}"))
        .collect();
    if !analysis.contract.return_type.is_empty() {
        entities.push(format!("return: {}", analysis.contract.return_type));
    }
    if !analysis.vault_context.trim().is_empty() {
        entities.push("vault_context_loaded".to_owned());
    }
    entities
}

pub fn edge_cases(analysis: &Analysis<'_>, flags: &Flags) -> Vec<String> {
    let mut edge_cases = edge_hints(analysis.description_lower);
    if analysis.task.language == CodeLanguage::BPlus
        && !edge_cases.iter().any(|item| item == "strict_no_else")
    {
        edge_cases.push("strict_no_else".to_owned());
    }
    if flags.require_branch && !edge_cases.iter().any(|item| item == "branch_required") {
        edge_cases.push("branch_required".to_owned());
    }
    if flags.require_loop && !edge_cases.iter().any(|item| item == "loop_required") {
        edge_cases.push("loop_required".to_owned());
    }
    edge_cases
}
