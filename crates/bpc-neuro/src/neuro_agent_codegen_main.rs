use crate::decoder_guard::parse_contract;
use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::CodeLanguage;

fn wants_main(task: &AgentTask) -> bool {
    let lower = task.task.as_deref().unwrap_or("").to_lowercase();
    if lower.contains("no main") || lower.contains("without main") || lower.contains("без main")
    {
        return false;
    }
    lower.contains("include main")
        || lower.contains("include a main")
        || lower.contains("include the main")
        || lower.contains("add main")
        || lower.contains("add a main")
        || lower.contains("with main")
        || lower.contains("добавь main")
        || lower.contains("с main")
        || lower.contains("main function")
        || lower.contains("main()")
}

fn call_args_from_task(task: &AgentTask, name: &str) -> Option<String> {
    let text = task.task.as_deref()?;
    let lower = text.to_lowercase();
    let needle = name.to_lowercase();
    let mut cursor = 0_usize;
    while cursor < lower.len() {
        let offset = lower.get(cursor..)?.find(&needle)?;
        let start = cursor.saturating_add(offset);
        let after = start.saturating_add(needle.len());
        if let Some(rest) = text.get(after..)
            && let Some(inner) = rest.strip_prefix('(')
            && let Some(close) = inner.find(')')
        {
            let args = inner.get(..close).unwrap_or("").trim();
            if !args.is_empty() {
                return Some(args.to_owned());
            }
        }
        cursor = after;
    }
    None
}

fn tail_numbers(text: &str, count: usize) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut numbers = Vec::new();
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_digit() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index = index.saturating_add(1);
            }
            numbers.push(text.get(start..index).unwrap_or("0").to_owned());
            continue;
        }
        index = index.saturating_add(1);
    }
    if numbers.len() <= count {
        return numbers;
    }
    numbers.split_off(numbers.len().saturating_sub(count))
}

fn default_arg_value(ty: &str) -> &'static str {
    match ty.trim() {
        "bool" => "false",
        "string" | "&str" => "\"\"",
        _ => "0",
    }
}

fn main_arguments(task: &AgentTask, name: &str, params: &[(String, String)]) -> Vec<String> {
    if let Some(args) = call_args_from_task(task, name) {
        return vec![args];
    }
    let text = task.task.as_deref().unwrap_or("");
    let numbers = tail_numbers(text, params.len());
    params
        .iter()
        .enumerate()
        .map(|(index, (_, ty))| {
            numbers
                .get(index)
                .cloned()
                .unwrap_or_else(|| default_arg_value(ty).to_owned())
        })
        .collect()
}

fn main_call(task: &AgentTask, name: &str, params: &[(String, String)]) -> String {
    if let Some(args) = call_args_from_task(task, name) {
        return format!("{name}({args})");
    }
    let values = main_arguments(task, name, params);
    match task.language {
        CodeLanguage::BPlus if params.len() >= 3 => {
            let named: Vec<String> = params
                .iter()
                .zip(values.iter())
                .map(|((param, _), value)| format!("{param}: {value}"))
                .collect();
            format!("{name}({})", named.join(", "))
        }
        _ => format!("{name}({})", values.join(", ")),
    }
}

fn integer_type(ty: &str) -> bool {
    matches!(
        ty.trim(),
        "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize"
    )
}

fn main_lines(task: &AgentTask) -> Vec<String> {
    let contract = parse_contract(&task.signature);
    let Some(name) = (!contract.name.is_empty()).then_some(contract.name.as_str()) else {
        return Vec::new();
    };
    let call = main_call(task, name, &contract.params);
    let ret = contract.return_type.trim();
    match task.language {
        CodeLanguage::Rust => {
            if ret.is_empty() || ret == "()" {
                vec![format!("{call};")]
            } else {
                vec![format!("println!(\"{{}}\", {call});")]
            }
        }
        CodeLanguage::BPlus => {
            if integer_type(ret) {
                vec![format!("print_i64({call})")]
            } else if ret == "bool" {
                vec![
                    format!("if {call} {{"),
                    "    print_i64(1)".to_owned(),
                    "}".to_owned(),
                ]
            } else {
                vec![call]
            }
        }
    }
}

pub fn append_main(out: &mut String, task: &AgentTask) {
    if !wants_main(task) {
        return;
    }
    let contract = parse_contract(&task.signature);
    if contract.name == "main" {
        return;
    }
    out.push('\n');
    out.push_str("fn main() {\n");
    for line in main_lines(task) {
        out.push_str("    ");
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("}\n");
}
