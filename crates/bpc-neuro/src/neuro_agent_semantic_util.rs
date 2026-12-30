use crate::decoder_guard::parse_contract;
use crate::neuro_agent_plan::{TaskIntent, TaskPlan};
use crate::neuro_agent_semantic_intent::intent_failure;
use crate::verify_pool_types::CodeLanguage;

fn has_token(text: &str, needle: &str) -> bool {
    text.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .any(|token| token == needle)
}

fn ident_count(source: &str, name: &str) -> usize {
    if name.is_empty() {
        return 0;
    }
    let bytes = source.as_bytes();
    let needle = name.as_bytes();
    let mut count = 0_usize;
    let mut index = 0_usize;
    while index < bytes.len() {
        let before = index == 0
            || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_');
        let end = index.saturating_add(needle.len());
        if before
            && end <= bytes.len()
            && bytes.get(index..end) == Some(needle)
            && (end == bytes.len()
                || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_'))
        {
            count = count.saturating_add(1);
            index = end;
            continue;
        }
        index = index.saturating_add(1);
    }
    count
}

fn replace_ident(source: &str, from: &str, to: &str) -> String {
    if from.is_empty() || from == to {
        return source.to_owned();
    }
    let bytes = source.as_bytes();
    let needle = from.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut index = 0_usize;
    while index < bytes.len() {
        let before = index == 0
            || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_');
        let end = index.saturating_add(needle.len());
        if before
            && end <= bytes.len()
            && bytes.get(index..end) == Some(needle)
            && (end == bytes.len()
                || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_'))
        {
            out.push_str(to);
            index = end;
            continue;
        }
        out.push(char::from(bytes[index]));
        index = index.saturating_add(1);
    }
    out
}

fn source_param_names(plan: &TaskPlan, source: &str) -> Vec<String> {
    let contract = parse_contract(source);
    if contract.params.len() == plan.params.len() {
        contract.params.into_iter().map(|(name, _)| name).collect()
    } else {
        plan.params
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    }
}

fn remap_condition(plan: &TaskPlan, condition: &str, names: &[String]) -> String {
    let mut out = condition.to_owned();
    for (index, (name, _)) in plan.params.iter().enumerate() {
        if let Some(replacement) = names.get(index) {
            out = replace_ident(&out, name, replacement);
        }
    }
    out
}

fn branch_markers(source: &str, language: CodeLanguage) -> usize {
    let if_count = source.matches("if ").count();
    match language {
        CodeLanguage::BPlus => if_count.saturating_add(source.matches("when").count()),
        CodeLanguage::Rust => if_count.saturating_add(source.matches("match ").count()),
    }
}

pub fn has_loop(source: &str) -> bool {
    source.contains("for ") || source.contains("while ") || source.contains("loop ")
}

pub fn all_params_used(source: &str, names: &[String]) -> bool {
    names.iter().all(|name| ident_count(source, name) > 1)
}

fn forbidden_reason(plan: &TaskPlan, source: &str) -> Option<String> {
    if source.contains("//") || source.contains("/*") {
        return Some("comments are forbidden".to_owned());
    }
    match plan.language {
        CodeLanguage::BPlus => {
            if has_token(source, "else") {
                Some("B-Plus source must not use else".to_owned())
            } else {
                None
            }
        }
        CodeLanguage::Rust => {
            if has_token(source, "unsafe") {
                Some("Rust source must not use unsafe".to_owned())
            } else if source.contains("panic!")
                || source.contains("todo!")
                || source.contains("unimplemented!")
                || source.contains(".unwrap()")
                || source.contains(".expect(")
            {
                Some("Rust source must not panic or unwrap".to_owned())
            } else {
                None
            }
        }
    }
}

fn condition_failure(
    plan: &TaskPlan,
    source: &str,
    names: &[String],
) -> Option<String> {
    let mut branch_conditions = 0_usize;
    for condition in &plan.conditions {
        if condition.starts_with("for ") {
            continue;
        }
        branch_conditions = branch_conditions.saturating_add(1);
        let expr = condition.strip_prefix("if ").unwrap_or(condition);
        let mapped = remap_condition(plan, expr, names);
        if !source.contains(&mapped) {
            return Some(format!("missing planned condition: {condition}"));
        }
    }
    if plan.requires.require_branch && branch_conditions > 0 {
        let needed = if plan.intent == TaskIntent::Classify {
            branch_conditions.max(2)
        } else {
            1
        };
        if branch_markers(source, plan.language) < needed {
            return Some(format!(
                "expected at least {needed} executable branches"
            ));
        }
    }
    None
}

fn failed_message(plan: &TaskPlan, source: &str, names: &[String]) -> Option<String> {
    if let Some(reason) = forbidden_reason(plan, source) {
        return Some(reason);
    }
    if source.lines().count() > 300 {
        return Some("generated file exceeds 300 lines".to_owned());
    }
    if plan.requires.require_branch && branch_markers(source, plan.language) == 0 {
        return Some("task requires branches but source has none".to_owned());
    }
    if let Some(reason) = condition_failure(plan, source, names) {
        return Some(reason);
    }
    if plan.requires.require_loop && !has_loop(source) {
        return Some("task requires a loop but source has none".to_owned());
    }
    for constant in &plan.constants {
        if let Some((name, _)) = constant.split_once('=') {
            if !source.contains(&format!("const {name}")) {
                return Some(format!("missing planned constant {name}"));
            }
            if ident_count(source, name) < 2 {
                return Some(format!("planned constant {name} is unused"));
            }
        }
    }
    intent_failure(plan, source, names)
}

pub fn semantic_message(plan: &TaskPlan, source: &str) -> Option<String> {
    let names = source_param_names(plan, source);
    failed_message(plan, source, &names)
}
