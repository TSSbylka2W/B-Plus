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

pub fn semantic_message(plan: &TaskPlan, source: &str) -> Option<String> {
    if let Some(reason) = forbidden_reason(plan, source) {
        return Some(reason);
    }
    if source.lines().count() > 300 {
        return Some("generated file exceeds 300 lines".to_owned());
    }
    None
}
