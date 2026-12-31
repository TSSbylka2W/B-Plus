use crate::decoder_guard::Contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::header_line;
use crate::verify_pool_types::CodeLanguage;

fn seq_source(name: &str, ty: &str) -> Option<String> {
    let trimmed = ty.trim();
    if trimmed == "&str" {
        return Some(format!("let {name}_seq = {name}.as_bytes();"));
    }
    if trimmed.starts_with("&[") && trimmed.ends_with(']') {
        return Some(format!("let {name}_seq = {name};"));
    }
    None
}

fn numeric(ty: &str) -> bool {
    matches!(
        ty.trim(),
        "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize"
    )
}

fn sequence_params(contract: &Contract) -> Option<(&str, &str, &str, &str)> {
    let mut found: Vec<(&str, &str)> = Vec::new();
    for (name, ty) in &contract.params {
        if seq_source(name, ty).is_some() {
            found.push((name.as_str(), ty.as_str()));
        }
    }
    if found.len() < 2 {
        return None;
    }
    let first = found.first()?;
    let second = found.get(1)?;
    Some((first.0, first.1, second.0, second.1))
}

fn wants_common_subsequence(lower: &str) -> bool {
    lower.contains("longest common subsequence")
        || lower.contains("common subsequence")
        || (lower.contains("dynamic programming") && lower.contains("subsequence"))
        || lower.contains("two strings") && lower.contains("lcs")
}

fn subseq_body(
    left: &str,
    right: &str,
    left_seq: &str,
    right_seq: &str,
    return_type: &str,
) -> String {
    let tail = if return_type == "usize" {
        "dp[n * width + m]".to_owned()
    } else {
        format!("dp[n * width + m] as {return_type}")
    };
    format!(
        "    {left_seq}\n    {right_seq}\n    let n = {left}_seq.len();\n    let m = {right}_seq.len();\n    let width = m + 1;\n    let mut dp: Vec<usize> = vec![0; (n + 1) * (m + 1)];\n    let mut i = 1usize;\n    while i <= n {{\n        let mut j = 1usize;\n        while j <= m {{\n            let index = i * width + j;\n            if {left}_seq[i - 1] == {right}_seq[j - 1] {{\n                dp[index] = dp[(i - 1) * width + (j - 1)] + 1;\n            }} else {{\n                let up = dp[(i - 1) * width + j];\n                let left = dp[i * width + (j - 1)];\n                dp[index] = if up > left {{ up }} else {{ left }};\n            }}\n            j += 1;\n        }}\n        i += 1;\n    }}\n    {tail}\n"
    )
}

pub fn dp_candidate(task: &AgentTask, contract: &Contract, text: &str) -> Option<String> {
    if task.language != CodeLanguage::Rust || task.signature.contains("struct ") {
        return None;
    }
    let lower = text.to_lowercase();
    if !wants_common_subsequence(&lower) {
        return None;
    }
    let return_type = contract.return_type.trim();
    if !numeric(return_type) {
        return None;
    }
    let (left, left_ty, right, right_ty) = sequence_params(contract)?;
    let left_seq = seq_source(left, left_ty)?;
    let right_seq = seq_source(right, right_ty)?;
    let body = subseq_body(left, right, &left_seq, &right_seq, return_type);
    Some(format!("{} {{\n{body}}}\n", header_line(task)))
}
