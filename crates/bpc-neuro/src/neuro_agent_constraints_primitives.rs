use crate::decoder_guard::Contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::header_line;
use crate::verify_pool_types::CodeLanguage;

fn function_source(task: &AgentTask, body: &str) -> String {
    let header = header_line(task);
    format!("{header} {{\n{body}}}\n")
}

fn borrowed_u8_slice(ty: &str) -> bool {
    let trimmed = ty.trim();
    trimmed.starts_with('&') && trimmed.contains("[u8]") && !trimmed.contains("[&[u8]]")
}

fn nested_byte_slices(ty: &str) -> bool {
    let trimmed = ty.trim();
    trimmed.starts_with('&') && trimmed.contains("[&[u8]]")
}

fn mutable_u8_slice(ty: &str) -> bool {
    let trimmed = ty.trim();
    trimmed.starts_with('&') && trimmed.contains("mut") && trimmed.contains("[u8]")
}

fn slice_count_candidate(task: &AgentTask, contract: &Contract, lower: &str) -> Option<String> {
    if contract.return_type.trim() != "usize" {
        return None;
    }
    let data = contract
        .params
        .iter()
        .find(|(_, ty)| borrowed_u8_slice(ty))
        .map(|(name, _)| name.as_str())?;
    let limit = contract
        .params
        .iter()
        .find(|(_, ty)| ty.trim() == "u8")
        .map(|(name, _)| name.as_str())?;
    if !lower.contains("count") || !lower.contains("greater") || !lower.contains("limit") {
        return None;
    }
    let body = format!(
        "    let mut count: usize = 0;\n    for byte in {data} {{\n        if *byte > {limit} {{\n            count += 1;\n        }}\n    }}\n    count\n"
    );
    Some(function_source(task, &body))
}

fn atomic_candidate(task: &AgentTask, contract: &Contract, lower: &str) -> Option<String> {
    if contract.return_type.trim() != "usize" || contract.params.len() != 2 {
        return None;
    }
    if !contract
        .params
        .iter()
        .all(|(_, ty)| ty.trim() == "usize")
    {
        return None;
    }
    if !lower.contains("atomicusize") || !lower.contains("fetch_add") {
        return None;
    }
    let value = contract.params.first().map(|(name, _)| name.as_str())?;
    let delta = contract.params.get(1).map(|(name, _)| name.as_str())?;
    let body = format!(
        "    use std::sync::atomic::{{AtomicUsize, Ordering}};\n    let counter = AtomicUsize::new({value});\n    let previous = counter.fetch_add({delta}, Ordering::SeqCst);\n    previous.wrapping_add({delta})\n"
    );
    Some(function_source(task, &body))
}

fn stream_candidate(task: &AgentTask, contract: &Contract, lower: &str) -> Option<String> {
    if contract.return_type.trim() != "usize" {
        return None;
    }
    let chunks = contract
        .params
        .iter()
        .find(|(_, ty)| nested_byte_slices(ty))
        .map(|(name, _)| name.as_str())?;
    if !lower.contains("chunk") || !lower.contains("0xaa") || !lower.contains("0x55") {
        return None;
    }
    let body = format!(
        "    let mut count: usize = 0;\n    let mut previous_aa = false;\n    for chunk in {chunks} {{\n        for byte in *chunk {{\n            if previous_aa && *byte == 0x55 {{\n                count += 1;\n                previous_aa = false;\n            }} else {{\n                previous_aa = *byte == 0xAA;\n            }}\n        }}\n    }}\n    count\n"
    );
    Some(function_source(task, &body))
}

fn mutable_slice_candidate(task: &AgentTask, contract: &Contract, lower: &str) -> Option<String> {
    if contract.return_type.trim() != "usize" {
        return None;
    }
    let data = contract
        .params
        .iter()
        .find(|(_, ty)| mutable_u8_slice(ty))
        .map(|(name, _)| name.as_str())?;
    let key = contract
        .params
        .iter()
        .find(|(_, ty)| ty.trim() == "u8")
        .map(|(name, _)| name.as_str())?;
    if !lower.contains("xor") || !lower.contains("zero") {
        return None;
    }
    let body = format!(
        "    let mut count: usize = 0;\n    for byte in {data}.iter_mut() {{\n        *byte ^= {key};\n        if *byte == 0 {{\n            count += 1;\n        }}\n    }}\n    count\n"
    );
    Some(function_source(task, &body))
}

pub fn primitive_candidates(task: &AgentTask, contract: &Contract, text: &str) -> Vec<String> {
    if task.language != CodeLanguage::Rust {
        return Vec::new();
    }
    let lower = text.to_lowercase();
    let mut out = Vec::new();
    if let Some(source) = slice_count_candidate(task, contract, &lower) {
        out.push(source);
    }
    if let Some(source) = atomic_candidate(task, contract, &lower) {
        out.push(source);
    }
    if let Some(source) = stream_candidate(task, contract, &lower) {
        out.push(source);
    }
    if let Some(source) = mutable_slice_candidate(task, contract, &lower) {
        out.push(source);
    }
    out
}
