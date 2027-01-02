use super::{TOP_VERIFY, contract_ok, delimiter_ok, select_top, stub_source};
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_plan::plan_task;
use crate::verify_pool_types::CodeLanguage;

#[test]
fn rejects_wrong_name_return_or_unused_params() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/pick.rs",
        "pub fn pick(a: i64, b: i64) -> i64",
    )
    .with_spec("Pick one input.");
    let good = "pub fn pick(a: i64, b: i64) -> i64 {\n    return a + b\n}\n";
    assert!(contract_ok(&task, good));
    assert!(delimiter_ok(good));
    assert!(!contract_ok(
        &task,
        "pub fn other(a: i64, b: i64) -> i64 {\n    return a + b\n}\n"
    ));
    assert!(!contract_ok(
        &task,
        "pub fn pick(a: i64, b: i64) -> i32 {\n    return a + b\n}\n"
    ));
    assert!(!contract_ok(
        &task,
        "pub fn pick(a: i64, b: i64) -> i64 {\n    return a\n}\n"
    ));
    assert!(!delimiter_ok(
        "pub fn pick(a: i64) -> i64 {\n    return a\n"
    ));
}

#[test]
fn selects_top_sixteen_by_static_key() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/pick.rs",
        "pub fn pick(a: i64, b: i64) -> i64",
    )
    .with_spec("Pick one input.");
    let plan = plan_task(&task, "");
    let mut sources = Vec::new();
    for index in 0..TOP_VERIFY {
        sources.push(format!(
            "pub fn pick(a: i64, b: i64) -> i64 {{\n    let bias = {index};\n    return a + b + bias\n}}\n"
        ));
    }
    let filtered = select_top(&task, &plan, sources, TOP_VERIFY);
    assert_eq!(filtered.len(), TOP_VERIFY);
    assert!(contract_ok(&task, &filtered[0]));
}

#[test]
fn drops_stub_and_missing_param_candidates() {
    let task = AgentTask::new(
        CodeLanguage::BPlus,
        "src/add.bplus",
        "fn add(left: i64, right: i64) -> i64",
    )
    .with_spec("Add two numbers.");
    let plan = plan_task(&task, "");
    let sources = vec![
        "fn add(left: i64, right: i64) -> i64 {\n    return 0\n}\n".to_owned(),
        "fn add(left: i64, right: i64) -> i64 {\n    return left\n}\n".to_owned(),
        "fn add(left: i64, right: i64) -> i64 {\n    return left + right\n}\n".to_owned(),
    ];
    let filtered = select_top(&task, &plan, sources, TOP_VERIFY);
    assert_eq!(filtered.len(), 1);
    assert!(filtered[0].contains("left + right"));
}

#[test]
fn contract_matches_target_name_not_helper_prefix() {
    let task = AgentTask::new(
        CodeLanguage::BPlus,
        "src/mod_solve.bplus",
        "fn mod_solve(value: i64, modulus: i64) -> i64",
    )
    .with_spec("Modular solve.");
    let helper =
        "fn mod_solve_step1(value: i64, modulus: i64) -> i64 {\n    return value + modulus\n}\n";
    assert!(!contract_ok(&task, helper));
    let pipeline = "fn mod_solve_step1(value: i64, modulus: i64) -> i64 {\n    return value + modulus\n}\n\nfn mod_solve(value: i64, modulus: i64) -> i64 {\n    let s1: i64 = mod_solve_step1(value: value, modulus: modulus)\n    return s1\n}\n";
    assert!(contract_ok(&task, pipeline));
}

#[test]
fn falls_back_to_balanced_stub_instead_of_empty() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/merge.rs",
        "pub fn merge_intervals(intervals: Vec<(i64, i64)>) -> Vec<(i64, i64)>",
    )
    .with_spec("merge overlapping intervals");
    let plan = plan_task(&task, "");
    let stub = "pub fn merge_intervals(intervals: Vec<(i64, i64)>) -> Vec<(i64, i64)> {\n    intervals\n}\n".to_owned();
    let filtered = select_top(&task, &plan, vec![stub], TOP_VERIFY);
    assert_eq!(filtered.len(), 1);
    assert!(filtered[0].contains("intervals"));
}

#[test]
fn fallback_limits_to_four_and_prefers_function_name() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/pick.rs",
        "pub fn pick(a: i64, b: i64) -> i64",
    )
    .with_spec("Pick one input.");
    let plan = plan_task(&task, "");
    let mut sources = Vec::new();
    for index in 0..6 {
        let name = if index >= 4 { "pick" } else { "other" };
        let ret = if index >= 4 { "i32" } else { "i64" };
        sources.push(format!(
            "pub fn {name}(a: i64, b: i64) -> {ret} {{\n    return a + b + {index}\n}}\n"
        ));
    }
    let filtered = select_top(&task, &plan, sources, TOP_VERIFY);
    assert_eq!(filtered.len(), 4);
    assert_eq!(
        filtered
            .iter()
            .filter(|item| item.contains("fn pick"))
            .count(),
        2
    );
}

#[test]
fn complex_lifetime_contract_reaches_candidates() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/exam_task.rs",
        "pub fn parse_packet<'a>(input: &'a [u8]) -> Result<(&'a [u8], usize), u8>",
    )
    .with_spec("zero-copy parser");
    let plan = plan_task(&task, "");
    let source = "pub fn parse_packet<'a>(input: &'a [u8]) -> Result<(&'a [u8], usize), u8> {\n    if input.len() < 2 {\n        return Err(0);\n    }\n    let len = usize::from(input[0]) * 256 + usize::from(input[1]);\n    if input.len() < len + 2 {\n        return Err(1);\n    }\n    Ok((&input[2..2 + len], len + 2))\n}\n";
    let filtered = select_top(&task, &plan, vec![source.to_owned()], TOP_VERIFY);
    assert_eq!(filtered.len(), 1);
    assert!(filtered[0].contains("parse_packet"));
}

#[test]
fn struct_and_impl_contracts_are_not_filtered_out() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/exam_task.rs",
        "pub struct StreamDecoder",
    )
    .with_spec("streaming decoder");
    let plan = plan_task(&task, "");
    let source = "pub struct StreamDecoder {\n    count: usize,\n}\n\nimpl StreamDecoder {\n    pub fn new() -> Self {\n        Self { count: 0 }\n    }\n    pub fn feed(&mut self, data: &[u8]) -> usize {\n        let mut lines = 0usize;\n        for byte in data {\n            if *byte == b'\\n' {\n                lines += 1;\n                self.count += 1;\n            }\n        }\n        lines\n    }\n}\n";
    let filtered = select_top(&task, &plan, vec![source.to_owned()], TOP_VERIFY);
    assert_eq!(filtered.len(), 1);
    assert!(filtered[0].contains("StreamDecoder"));
}

#[test]
fn rejects_malformed_complex_candidates() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/exam_task.rs",
        "pub fn parse_packet<'a>(input: &'a [u8]) -> Result<(&'a [u8], usize), u8>",
    )
    .with_spec("zero-copy parser");
    let plan = plan_task(&task, "");
    let malformed = "+broken\n".to_owned();
    let arrow = "> broken\n".to_owned();
    let valid = "pub fn parse_packet<'a>(input: &'a [u8]) -> Result<(&'a [u8], usize), u8> {\n    Err(0)\n}\n".to_owned();
    let filtered = select_top(&task, &plan, vec![malformed, arrow, valid], TOP_VERIFY);
    assert_eq!(filtered.len(), 1);
    assert!(filtered[0].contains("parse_packet"));
}

#[test]
fn stub_source_detects_literal_and_empty_constructors() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/parse_i64.rs",
        "pub fn parse_i64(input: &str) -> Option<i64>",
    )
    .with_spec("parse signed integer from string with whitespace, sign and overflow checks");
    let plan = plan_task(&task, "");
    let stubs = [
        "pub fn parse_i64(input: &str) -> Option<i64> {\n    None\n}\n",
        "pub fn parse_i64(input: &str) -> Option<i64> {\n    return None\n}\n",
        "pub fn parse_i64(input: &str) -> Option<i64> {\n    0\n}\n",
        "pub fn parse_i64(input: &str) -> Option<i64> {\n    unimplemented!()\n}\n",
    ];
    for stub in stubs {
        assert!(stub_source(&task, &plan, stub), "{stub}");
    }
    let real = "pub fn parse_i64(input: &str) -> Option<i64> {\n    let mut total = 0_i64;\n    for byte in input.bytes() {\n        if byte.is_ascii_digit() {\n            total = total * 10 + i64::from(byte - b'0');\n        }\n    }\n    Some(total)\n}\n";
    assert!(!stub_source(&task, &plan, real));
}

#[test]
fn rescue_prefers_real_attempt_over_balanced_stub() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/parse_i64.rs",
        "pub fn parse_i64(input: &str) -> Option<i64>",
    )
    .with_spec("parse signed integer from string with whitespace, sign and overflow checks");
    let plan = plan_task(&task, "");
    let stub = "pub fn parse_i64(input: &str) -> Option<i64> {\n    None\n}\n".to_owned();
    let real = "pub fn parse_i64(input: &str) -> i64 {\n    let mut total = 0_i64;\n    for byte in input.bytes() {\n        total = total + 1;\n    }\n    total\n}\n".to_owned();
    let filtered = select_top(&task, &plan, vec![stub, real], TOP_VERIFY);
    assert_eq!(filtered.len(), 1);
    assert!(filtered[0].contains("for byte"), "{}", filtered[0]);
}

#[test]
fn unbalanced_candidates_can_still_return_empty() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/pick.rs",
        "pub fn pick(a: i64, b: i64) -> i64",
    )
    .with_spec("Pick one input.");
    let plan = plan_task(&task, "");
    let broken = "pub fn pick(a: i64, b: i64) -> i64 {\n    return a + b\n".to_owned();
    assert_eq!(select_top(&task, &plan, vec![broken], TOP_VERIFY).len(), 0);
}
