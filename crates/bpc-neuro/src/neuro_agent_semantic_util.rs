use crate::neuro_agent_plan::TaskPlan;
use crate::verify_pool_types::CodeLanguage;

fn has_token(text: &str, needle: &str) -> bool {
    text.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .any(|token| token == needle)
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

fn body_text(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut depth = 0_usize;
    for ch in source.chars() {
        if ch == '{' {
            depth = depth.saturating_add(1);
            continue;
        }
        if ch == '}' {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth > 0 {
            out.push(ch);
        }
    }
    out
}

pub fn all_params_used_in(body: &str, names: &[String]) -> bool {
    names.iter().all(|name| has_token(body, name))
}

pub fn has_loop_in(body: &str) -> bool {
    body.contains("while ") || body.contains("for ")
}

pub fn semantic_message(plan: &TaskPlan, source: &str) -> Option<String> {
    if let Some(reason) = forbidden_reason(plan, source) {
        return Some(reason);
    }
    if source.lines().count() > 300 {
        return Some("generated file exceeds 300 lines".to_owned());
    }
    let names: Vec<String> = plan
        .params
        .iter()
        .filter(|(_, ty)| ty.trim() != "Global")
        .map(|(name, _)| name.clone())
        .collect();
    let body = body_text(source);
    crate::neuro_agent_semantic_intent::intent_failure(plan, &body, &names)
}

#[cfg(test)]
mod tests {
    use crate::neuro_agent::AgentTask;
    use crate::neuro_agent_plan::plan_task;
    use crate::neuro_agent_semantic::semantic_check;
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn signature_arrow_does_not_satisfy_body_intent() {
        let task = AgentTask::new(
            CodeLanguage::BPlus,
            "src/abs_value.bplus",
            "fn abs_value(value: i64, extra: i64) -> i64",
        )
        .with_spec("Return the absolute value and keep extra.");
        let plan = plan_task(&task, "");
        let bad_abs = "fn abs_value(value: i64, extra: i64) -> i64 {\n    return value + extra\n}\n";
        assert_ne!(semantic_check(&plan, bad_abs).len(), 0);
        let add_task = AgentTask::new(
            CodeLanguage::BPlus,
            "src/add_pair.bplus",
            "fn add_pair(first: i64, second: i64) -> i64",
        )
        .with_spec("Add two numbers.");
        let add_plan = plan_task(&add_task, "");
        let bad_add =
            "fn add_pair(first: i64, second: i64) -> i64 {\n    return first * second\n}\n";
        assert_ne!(semantic_check(&add_plan, bad_add).len(), 0);
        let clamp_task = AgentTask::new(
            CodeLanguage::BPlus,
            "src/clamp_range.bplus",
            "fn clamp_range(value: i64, low: i64, high: i64) -> i64",
        )
        .with_spec("Clamp value into range between low and high.");
        let clamp_plan = plan_task(&clamp_task, "");
        let bad_clamp =
            "fn clamp_range(value: i64, low: i64, high: i64) -> i64 {\n    return value + low + high\n}\n";
        assert_ne!(semantic_check(&clamp_plan, bad_clamp).len(), 0);
        let good_clamp = "fn clamp_range(value: i64, low: i64, high: i64) -> i64 {\n    if value < low { return low }\n    if value > high { return high }\n    return value\n}\n";
        assert_eq!(semantic_check(&clamp_plan, good_clamp).len(), 0);
    }
}
