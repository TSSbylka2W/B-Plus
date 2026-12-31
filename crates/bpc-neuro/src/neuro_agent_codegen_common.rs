use crate::decoder_guard::{header_text, parse_contract};
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_plan::TaskPlan;
use crate::neuro_agent_plan_intent::has_any;
use crate::verify_pool_types::CodeLanguage;

pub fn task_lower(task: &AgentTask) -> String {
    format!(
        "{} {} {}",
        task.signature,
        task.task.as_deref().unwrap_or(""),
        task.target_file
    )
    .to_lowercase()
}

pub fn header_line(task: &AgentTask) -> String {
    let signature = task.signature.trim();
    let clean = header_text(signature);
    if clean.contains("fn ") {
        if task.language == CodeLanguage::Rust
            && clean.trim_start().starts_with("fn ")
        {
            return format!("pub {clean}");
        }
        return clean;
    }
    let contract = parse_contract(signature);
    let params: Vec<String> = contract
        .params
        .iter()
        .map(|(name, ty)| format!("{name}: {ty}"))
        .collect();
    let prefix = match task.language {
        CodeLanguage::Rust => "pub fn ",
        CodeLanguage::BPlus => "fn ",
    };
    let name = if contract.name.is_empty() {
        "solution"
    } else {
        contract.name.as_str()
    };
    let ret = if contract.return_type.is_empty() {
        String::new()
    } else {
        format!(" -> {}", contract.return_type)
    };
    format!("{prefix}{name}({}){ret}", params.join(", "))
}

pub fn scalar_params(plan: &TaskPlan) -> Vec<&str> {
    plan.params
        .iter()
        .filter(|(_, ty)| {
            let trimmed = ty.trim();
            !trimmed.starts_with('[')
                && !trimmed.starts_with("&[")
                && !trimmed.starts_with("Vec<")
                && trimmed != "Global"
        })
        .map(|(name, _)| name.as_str())
        .collect()
}

pub fn assemble(task: &AgentTask, top: &[String], body: &[String]) -> String {
    let mut out = String::new();
    for item in top {
        out.push_str(item);
        out.push_str("\n\n");
    }
    out.push_str(&header_line(task));
    out.push_str(" {\n");
    for line in body {
        out.push_str("    ");
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("}\n");
    crate::neuro_agent_codegen_main::append_main(&mut out, task);
    out
}

pub fn compare_op(lower: &str) -> &'static str {
    if has_any(lower, &["less", "below", "smaller", "меньше"]) {
        "<"
    } else {
        ">"
    }
}

pub fn array_length(ty: &str) -> usize {
    crate::neuro_agent_plan_text::array_fixed_length(ty)
        .and_then(|value| usize::try_from(value).ok())
        .unwrap_or(4)
}

pub fn is_numeric(ty: &str) -> bool {
    matches!(
        ty.trim(),
        "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize"
    )
}

pub fn numeric_type(plan: &TaskPlan) -> String {
    let primary = plan.primary_type().trim();
    if is_numeric(primary) {
        return primary.to_owned();
    }
    let ret = plan.return_type.trim();
    if is_numeric(ret) {
        return ret.to_owned();
    }
    "i64".to_owned()
}

pub fn constant_parts(plan: &TaskPlan) -> Vec<(String, String)> {
    plan.constants
        .iter()
        .filter_map(|item| {
            item.split_once('=')
                .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
        })
        .collect()
}

pub fn const_value(plan: &TaskPlan, wanted: &str) -> Option<String> {
    constant_parts(plan)
        .into_iter()
        .find(|(name, _)| name == wanted)
        .map(|(_, value)| value)
}

fn wrapped_literal(inner: &str) -> String {
    let trimmed = inner.trim();
    if trimmed == "()" || trimmed.is_empty() {
        return "()".to_owned();
    }
    if trimmed == "bool" {
        return "false".to_owned();
    }
    if trimmed == "&str" || trimmed == "String" {
        return "\"\"".to_owned();
    }
    if trimmed.starts_with("Option<") {
        return "None".to_owned();
    }
    "0".to_owned()
}

pub fn default_literal(return_type: &str) -> String {
    let trimmed = return_type.trim();
    if trimmed.strip_prefix("Option<").is_some() {
        return "None".to_owned();
    }
    if let Some(rest) = trimmed.strip_prefix("Result<") {
        let inner = rest.split(',').next().unwrap_or("");
        return format!("Ok({})", wrapped_literal(inner));
    }
    match trimmed {
        "bool" => "false".to_owned(),
        "string" | "&str" => "\"\"".to_owned(),
        "()" | "void" | "" => String::new(),
        _ => "0".to_owned(),
    }
}

pub fn default_literal_rust(return_type: &str) -> String {
    let trimmed = return_type.trim();
    if trimmed.strip_prefix("Option<").is_some() {
        return "None".to_owned();
    }
    if let Some(rest) = trimmed.strip_prefix("Result<") {
        let inner = rest.split(',').next().unwrap_or("");
        return format!("Ok({})", default_literal_rust(inner));
    }
    if trimmed.starts_with("Vec<") || trimmed.starts_with("vec<") {
        return "Vec::new()".to_owned();
    }
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        if let Some((inner, tail)) = trimmed[1..trimmed.len() - 1].rsplit_once(';') {
            let count = tail.trim();
            let value = default_literal_rust(inner);
            if !count.is_empty() && !value.is_empty() {
                return format!("[{value}; {count}]");
            }
        }
        return "Vec::new()".to_owned();
    }
    if trimmed.starts_with("&[") {
        return "&[]".to_owned();
    }
    match trimmed {
        "bool" => "false".to_owned(),
        "String" => "String::new()".to_owned(),
        "&str" | "str" => "\"\"".to_owned(),
        "char" => "'\\0'".to_owned(),
        "()" | "" => String::new(),
        _ => "0".to_owned(),
    }
}

pub fn classify_arms(plan: &TaskPlan) -> (Vec<(String, String)>, String) {
    let mut conditions: Vec<String> = plan
        .conditions
        .iter()
        .filter_map(|condition| condition.strip_prefix("if ").map(str::to_owned))
        .collect();
    if conditions.is_empty() {
        conditions.push(format!("{} < 0", plan.primary_param()));
    }
    let mut arms = Vec::new();
    for (index, condition) in conditions.iter().enumerate() {
        let result = plan
            .labels
            .get(index)
            .copied()
            .or_else(|| plan.labels.last().copied())
            .unwrap_or(0);
        arms.push((condition.clone(), result.to_string()));
    }
    let fallback = plan
        .labels
        .get(arms.len())
        .copied()
        .or_else(|| plan.labels.last().copied())
        .unwrap_or(0)
        .to_string();
    (arms, fallback)
}
