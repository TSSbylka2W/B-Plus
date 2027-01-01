use super::{AgentTask, run_agent_task};
use crate::neuro_agent_plan::plan_task;
use crate::neuro_agent_semantic::{semantic_check, semantic_gate};
use crate::verify_pool::CodeLanguage;
use crate::verify_pool_types::Reward;
use std::fs;

fn temp_root(label: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("bpc-neuro-agent-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

#[test]
fn agent_verifies_attached_test() {
    let root = temp_root("test");
    let test = "#[test]\nfn check_add() { assert_eq!(crate::add(2, 3), 5); }\n";
    let task = AgentTask {
        batch: 4,
        iterations: 2,
        ..AgentTask::new(
            CodeLanguage::Rust,
            "src/tested.rs",
            "pub fn add(left: i64, right: i64) -> i64",
        )
        .with_test(test)
    };
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn agent_rejects_failing_attached_test() {
    let root = temp_root("test-fail");
    let test = "#[test]\nfn check_add() { assert_eq!(crate::add(2, 3), 2); }\n";
    let task = AgentTask {
        batch: 4,
        iterations: 2,
        ..AgentTask::new(
            CodeLanguage::Rust,
            "src/tested.rs",
            "pub fn add(left: i64, right: i64) -> i64",
        )
        .with_test(test)
    };
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(
        !outcome.success,
        "failing test must not pass: {}",
        outcome.code
    );
    assert!(outcome.diagnostics.contains("E-ORACLE-TEST"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn semantic_gate_rejects_forbidden_structure_only() {
    let mut task = AgentTask {
        batch: 4,
        iterations: 2,
        ..AgentTask::new(
            CodeLanguage::Rust,
            "src/classify.rs",
            "fn classify(input: i64) -> i64",
        )
    };
    task.task =
        Some("Return -1 if negative, 0 if zero, 1 if below threshold 10, otherwise 2".to_owned());
    let plan = plan_task(&task, "");
    let source = "fn classify(input: i64) -> i64 {\n    if input < 0 { return -1 }\n    if input == 0 { return 0 }\n    if input < 10 { return 1 }\n    return 2\n}\n";
    assert_eq!(semantic_check(&plan, source), Vec::new());
    assert!(semantic_gate(&plan, source, &Reward::passed()).passed);
    let commented = "fn classify(input: i64) -> i64 {\n    // comment\n    return input\n}\n";
    assert_ne!(semantic_check(&plan, commented), Vec::new());
    let gated = semantic_gate(&plan, commented, &Reward::passed());
    assert!(!gated.passed);
    assert!(gated.value_milli < 1000);
    assert_eq!(
        gated.diagnostics.first().map(|item| item.code.as_str()),
        Some("E-SEM")
    );
}
