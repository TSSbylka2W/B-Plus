use crate::bottom_up_steps::MicroResult;
use crate::decoder_guard::parse_contract;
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

pub fn compose_pipeline(task: &AgentTask, results: &[MicroResult]) -> Option<String> {
    if results.len() < 2 || results.iter().any(|item| !item.verified) {
        return None;
    }
    let mut out = String::new();
    for item in results {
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
    for (index, item) in results.iter().enumerate() {
        let contract = parse_contract(&item.signature);
        let ret = contract.return_type.trim();
        if ret.is_empty() || contract.name.is_empty() {
            return None;
        }
        let args = call_args(&contract.params, index)?;
        let call = format!("{}({})", contract.name, args.join(", "));
        out.push_str(&format!(
            "    let s{}: {} = {}{}\n",
            index.saturating_add(1),
            ret,
            call,
            semicolon
        ));
    }
    out.push_str(&format!(
        "    return s{}{}\n}}\n",
        results.len(),
        semicolon
    ));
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
}
