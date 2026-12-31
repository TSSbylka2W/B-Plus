use crate::bottom_up_plan::{is_slice_type, scalar_type};
use crate::decoder_guard::parse_contract;
use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::{CodeLanguage, Reward, diagnostic_item};

fn body_slice(source: &str) -> Option<&str> {
    let start = source.find('{')?;
    let end = source.rfind('}')?;
    if end <= start {
        return None;
    }
    source.get(start.saturating_add(1)..end)
}

pub fn nontrivial_source(task: &AgentTask, source: &str) -> bool {
    let Some(body) = body_slice(source) else {
        return false;
    };
    let contract = parse_contract(&task.signature);
    let all_used = contract
        .params
        .iter()
        .all(|(name, _)| body.matches(name.as_str()).count() > 0);
    if !all_used {
        return false;
    }
    let operators = [
        " + ", " - ", " * ", " / ", " % ", " & ", " | ", " ^ ", " << ", " >> ", " == ", " != ",
        " < ", " > ", "&&", "||", "if ", "while ", "for ", "match ", "when ", "if(", "while(",
        "^", "%", "*", "/", "<<", ">>", "==", "!=", "||", "&&",
    ];
    operators.iter().any(|operator| body.contains(operator))
}

fn scalar_max(ty: &str) -> Option<&'static str> {
    match ty.trim() {
        "i8" => Some("i8::MAX"),
        "i16" => Some("i16::MAX"),
        "i32" => Some("i32::MAX"),
        "i64" => Some("i64::MAX"),
        "isize" => Some("isize::MAX"),
        "u8" => Some("u8::MAX"),
        "u16" => Some("u16::MAX"),
        "u32" => Some("u32::MAX"),
        "u64" => Some("u64::MAX"),
        "usize" => Some("usize::MAX"),
        _ => None,
    }
}

fn rust_scalar_values(ty: &str) -> Option<[String; 3]> {
    if ty.trim() == "bool" {
        return Some([
            "false".to_owned(),
            "true".to_owned(),
            "true".to_owned(),
        ]);
    }
    let max = scalar_max(ty)?;
    Some(["0".to_owned(), "1".to_owned(), max.to_owned()])
}

fn rust_slice_values(ty: &str) -> Option<[String; 3]> {
    let clean = ty.trim();
    let (mutable, rest) = if let Some(inner) = clean.strip_prefix("&mut ") {
        (true, inner)
    } else if let Some(inner) = clean.strip_prefix('&') {
        (false, inner)
    } else {
        (false, clean)
    };
    let inner = rest.strip_prefix('[')?.strip_suffix(']')?;
    if !scalar_type(inner) {
        return None;
    }
    let max = if inner == "bool" {
        "true".to_owned()
    } else {
        scalar_max(inner)?.to_owned()
    };
    let empty = if mutable {
        "&mut [0]".to_owned()
    } else {
        "&[]".to_owned()
    };
    let lead = if mutable { "&mut " } else { "&" };
    let one = format!("{lead}[1]");
    let many = format!("{lead}[0, 1, {max}]");
    Some([empty, one, many])
}

fn rust_arg_values(ty: &str) -> Option<[String; 3]> {
    if is_slice_type(ty) {
        return rust_slice_values(ty);
    }
    if ty.trim() == "&str" {
        return Some([
            "\"\"".to_owned(),
            "\"a\"".to_owned(),
            "\"abc\"".to_owned(),
        ]);
    }
    rust_scalar_values(ty)
}

fn rust_probe_module(task: &AgentTask) -> Option<String> {
    let contract = parse_contract(&task.signature);
    if contract.name.is_empty() {
        return None;
    }
    let args: Option<Vec<[String; 3]>> = contract
        .params
        .iter()
        .map(|(_, ty)| rust_arg_values(ty))
        .collect();
    let args = args?;
    let call = |variant: usize| -> String {
        let rendered: Vec<&str> = args
            .iter()
            .filter_map(|item| item.get(variant).map(String::as_str))
            .collect();
        format!("{}({})", contract.name, rendered.join(", "))
    };
    let (first, second, third) = (call(0), call(1), call(2));
    Some(format!(
        "#[cfg(test)]\nmod __bpc_micro_probe {{\n    use super::*;\n    #[test]\n    fn boundary_outputs_vary() {{\n        let first = {first};\n        let second = {second};\n        let third = {third};\n        assert!(first != second || second != third || first != third, \"micro step is constant on boundary inputs\");\n    }}\n}}\n"
    ))
}

fn bplus_values(ty: &str) -> Option<[String; 3]> {
    match ty.trim() {
        "i64" | "i32" | "i16" | "i8" | "isize" | "u64" | "u32" | "u16" | "u8" | "usize" => Some([
            "0".to_owned(),
            "1".to_owned(),
            "9223372036854775807".to_owned(),
        ]),
        "bool" => Some([
            "false".to_owned(),
            "true".to_owned(),
            "true".to_owned(),
        ]),
        _ => None,
    }
}

fn bplus_probe_block(task: &AgentTask) -> Option<String> {
    let contract = parse_contract(&task.signature);
    if contract.name.is_empty() {
        return None;
    }
    let args: Option<Vec<[String; 3]>> = contract
        .params
        .iter()
        .map(|(_, ty)| bplus_values(ty))
        .collect();
    let args = args?;
    let ret = contract.return_type.trim();
    let typed = match ret {
        "bool" => "bool",
        "" | "()" | "void" => return None,
        _ if scalar_type(ret) => ret,
        _ => return None,
    };
    let call = |variant: usize| -> String {
        let rendered: Vec<&str> = args
            .iter()
            .filter_map(|item| item.get(variant).map(String::as_str))
            .collect();
        format!("{}({})", contract.name, rendered.join(", "))
    };
    let mut out = String::new();
    out.push_str("test \"__bpc_micro_probe\" {\n");
    out.push_str(&format!("    let first: {typed} = {}\n", call(0)));
    out.push_str(&format!("    let second: {typed} = {}\n", call(1)));
    out.push_str(&format!("    let third: {typed} = {}\n", call(2)));
    out.push_str("    assert(first != second || second != third || first != third)\n");
    out.push_str("}\n");
    Some(out)
}

fn trivial_reward(message: &str) -> Reward {
    Reward::from_diagnostics(vec![diagnostic_item(
        "E-MICRO-TRIVIAL",
        message,
        0,
        1,
        false,
    )])
}

pub fn verify_micro_candidate(task: &AgentTask, source: &str) -> Reward {
    if !nontrivial_source(task, source) {
        return trivial_reward("micro step must use every parameter and a nontrivial operator");
    }
    match task.language {
        CodeLanguage::Rust => {
            let Some(probe) = rust_probe_module(task) else {
                return trivial_reward("micro step signature cannot be probed on boundary inputs");
            };
            let combined = format!("{source}\n{probe}\n");
            crate::iron_oracle::verify_task_reward(task, &combined)
        }
        CodeLanguage::BPlus => {
            let Some(probe) = bplus_probe_block(task) else {
                return trivial_reward("micro step signature cannot be probed on boundary inputs");
            };
            let mut probe_task = task.clone();
            probe_task.test = Some(probe);
            crate::iron_oracle::verify_task_reward(&probe_task, source)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::verify_micro_candidate;
    use crate::neuro_agent::AgentTask;
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn rejects_constant_stub_and_accepts_boundary_varying_rust_step() {
        let task = AgentTask::new(
            CodeLanguage::Rust,
            "src/probe.rs",
            "pub fn probe_step(value: i64) -> i64",
        );
        let stub = "pub fn probe_step(value: i64) -> i64 {\n    return 0\n}\n";
        assert!(!verify_micro_candidate(&task, stub).passed);
        let good = "pub fn probe_step(value: i64) -> i64 {\n    return value ^ 1\n}\n";
        let reward = verify_micro_candidate(&task, good);
        assert!(reward.passed, "{:?}", reward.diagnostics);
    }

    #[test]
    fn probe_supports_slice_parameters() {
        let task = AgentTask::new(
            CodeLanguage::Rust,
            "src/probe.rs",
            "pub fn probe_slice(input: &[i64]) -> bool",
        );
        let stub = "pub fn probe_slice(input: &[i64]) -> bool {\n    return false\n}\n";
        assert!(!verify_micro_candidate(&task, stub).passed);
        let good =
            "pub fn probe_slice(input: &[i64]) -> bool {\n    return input.len() > 0\n}\n";
        let reward = verify_micro_candidate(&task, good);
        assert!(reward.passed, "{:?}", reward.diagnostics);
    }
}
