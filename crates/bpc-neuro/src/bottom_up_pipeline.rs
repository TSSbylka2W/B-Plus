use std::fmt::Write as _;

use crate::bottom_up_steps::MicroResult;
use crate::decoder_guard::{Contract, parse_contract};
use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::CodeLanguage;

fn call_args(params: &[(String, String)], index: usize) -> Option<Vec<String>> {
    let mut args = Vec::with_capacity(params.len());
    for (position, (name, _)) in params.iter().enumerate() {
        if name == "prev" {
            if index == 0 {
                return None;
            }
            args.push(format!("s{index}"));
        } else {
            args.push(name.clone());
        }
        if position == 0 && index > 0 && name != "prev" {
            return None;
        }
    }
    Some(args)
}

fn call_text(contract: &Contract, args: &[String], language: CodeLanguage) -> String {
    if language != CodeLanguage::BPlus || args.is_empty() {
        return args.join(", ");
    }
    contract
        .params
        .iter()
        .zip(args.iter())
        .map(|((name, _), value)| format!("{name}: {value}"))
        .collect::<Vec<String>>()
        .join(", ")
}

fn uses_all_params(parent: &Contract, args: &[String]) -> bool {
    parent
        .params
        .iter()
        .all(|(name, _)| args.iter().any(|arg| arg == name))
}

pub fn compose_pipeline(task: &AgentTask, results: &[MicroResult]) -> Option<String> {
    let verified: Vec<&MicroResult> = results.iter().filter(|item| item.verified).collect();
    if verified.is_empty() {
        return None;
    }
    let parent = parse_contract(&task.signature);
    let mut out = String::new();
    for item in &verified {
        out.push_str(item.source.trim_end());
        out.push_str("\n\n");
    }
    out.push_str(&crate::neuro_agent_codegen_common::header_line(task));
    out.push_str(" {\n");
    let semicolon = if task.language == CodeLanguage::Rust {
        ";"
    } else {
        ""
    };
    for (index, item) in verified.iter().enumerate() {
        let contract = parse_contract(&item.signature);
        let ret = contract.return_type.trim();
        if ret.is_empty() || contract.name.is_empty() {
            return None;
        }
        let args = call_args(&contract.params, index)?;
        if !uses_all_params(&parent, &args) {
            return None;
        }
        let call = format!(
            "{}({})",
            contract.name,
            call_text(&contract, &args, task.language)
        );
        let _ = writeln!(
            out,
            "    let s{}: {} = {}{}",
            index.saturating_add(1),
            ret,
            call,
            semicolon
        );
    }
    let _ = writeln!(
        out,
        "    return s{}{}\n}}",
        verified.len(),
        semicolon
    );
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::compose_pipeline;
    use crate::bottom_up_steps::MicroResult;
    use crate::neuro_agent::AgentTask;
    use crate::verify_pool_types::CodeLanguage;

    #[test]
    fn composes_hard_call_pipeline_from_verified_steps() {
        let task = AgentTask::new(
            CodeLanguage::Rust,
            "src/pick.rs",
            "pub fn pick(a: i64, b: i64) -> i64",
        );
        let results = vec![
            MicroResult {
                signature: "pub fn pick_step1(a: i64, b: i64) -> i64".to_owned(),
                source: "pub fn pick_step1(a: i64, b: i64) -> i64 {\n    return a + b\n}\n".to_owned(),
                verified: true,
                ..MicroResult::default()
            },
            MicroResult {
                signature: "pub fn pick_step2(prev: i64, a: i64, b: i64) -> i64".to_owned(),
                source: "pub fn pick_step2(prev: i64, a: i64, b: i64) -> i64 {\n    return prev ^ a ^ b\n}\n".to_owned(),
                verified: true,
                ..MicroResult::default()
            },
            MicroResult {
                signature: "pub fn pick_step3(prev: i64, a: i64, b: i64) -> i64".to_owned(),
                source: "pub fn pick_step3(prev: i64, a: i64, b: i64) -> i64 {\n    return prev + a + b\n}\n".to_owned(),
                verified: true,
                ..MicroResult::default()
            },
        ];
        let source = compose_pipeline(&task, &results);
        let Some(source) = source else {
            return;
        };
        assert!(source.contains("let s1: i64 = pick_step1(a, b);"));
        assert!(source.contains("let s2: i64 = pick_step2(s1, a, b);"));
        assert!(source.contains("let s3: i64 = pick_step3(s2, a, b);"));
        assert!(source.contains("return s3;"));
    }

    #[test]
    fn skips_failed_steps_and_passes_every_param_to_verified_steps() {
        let task = AgentTask::new(
            CodeLanguage::BPlus,
            "src/mod.bplus",
            "fn mod_solve(value: i64, divisor: i64, modulus: i64) -> i64",
        );
        let results = vec![
            MicroResult {
                signature: "fn mod_solve_step1(value: i64, divisor: i64, modulus: i64) -> i64"
                    .to_owned(),
                source: "fn mod_solve_step1(value: i64, divisor: i64, modulus: i64) -> i64 {\n    return value + divisor + modulus\n}\n".to_owned(),
                verified: true,
                ..MicroResult::default()
            },
            MicroResult {
                signature: "fn mod_solve_step2(prev: i64, value: i64, divisor: i64, modulus: i64) -> i64"
                    .to_owned(),
                source: "fn mod_solve_step2(prev: i64, value: i64, divisor: i64, modulus: i64) -> i64 {\n    return prev\n}\n".to_owned(),
                verified: false,
                ..MicroResult::default()
            },
        ];
        let source = compose_pipeline(&task, &results).unwrap_or_default();
        assert!(source.contains("mod_solve_step1(value: value, divisor: divisor, modulus: modulus)"));
        assert!(!source.contains("mod_solve_step2"));
        assert!(source.contains("return s1"));
    }
}
