use super::split_complexity;
use crate::neuro_agent::AgentTask;
use std::fmt::Write as _;
use crate::verify_pool_types::{CodeLanguage, VerifyDiagnostic};

fn complexity_item(name: &str) -> VerifyDiagnostic {
    VerifyDiagnostic {
        code: "E0535".to_owned(),
        message: format!("function `{name}` has cyclomatic complexity 16 (limit 12)"),
        start: 30,
        end: 746,
        penalty_milli: -1,
        syntax: false,
        progress_milli: 0,
    }
}

fn fsm_source() -> String {
    let mut source = String::from(
        "const GUARD_VALUE_3: i64 = 3\n\nfn fsm_step(current: i64, signal: i64) -> i64 {\n",
    );
    for (current, signal, value) in [
        ("0", "0", "(2 * 16) + 1"),
        ("0", "1", "(1 * 16) + 1"),
        ("1", "0", "(GUARD_VALUE_3 * 16) + 2"),
        ("1", "1", "(2 * 16) + 2"),
        ("2", "0", "(1 * 16) + 4"),
        ("2", "1", "(0 * 16) + 4"),
        ("GUARD_VALUE_3", "0", "(2 * 16) + 8"),
        ("GUARD_VALUE_3", "1", "(1 * 16) + 8"),
    ] {
        let _ = write!(
            source,
            "    if (current == {current}) && (signal == {signal}) {{\n        return {value}\n    }}\n"
        );
    }
    source.push_str("    return -1\n}\n");
    source
}

#[test]
fn splits_long_guard_chain_into_helper() {
    let mut source = String::from("fn f(a: i64, b: i64) -> i64 {\n");
    for index in 0..10 {
        let _ = write!(
            source,
            "    if a == {index} && b == 1 {{\n        return {}\n    }}\n",
            index + 2
        );
    }
    source.push_str("    return 0\n}\n");
    let item = complexity_item("f");
    let fixed = split_complexity(&source, &item).expect("split");
    assert!(fixed.contains("fn f_part1("));
    assert!(fixed.contains("if part !="));
    assert!(fixed.contains("return 0"));
}

#[test]
fn splits_fsm_guard_chain() {
    let source = "const GUARD_VALUE_3: i64 = 3\n\nfn fsm_step(current: i64, signal: i64) -> i64 {\n    if (current == 0) && (signal == 0) {\n        return (2 * 16) + 1\n    }\n    if (current == 1) && (signal == 0) {\n        return (GUARD_VALUE_3 * 16) + 2\n    }\n    if (current == 2) && (signal == 1) {\n        return (0 * 16) + 4\n    }\n    if (current == GUARD_VALUE_3) && (signal == 1) {\n        return (1 * 16) + 8\n    }\n    return -1\n}\n";
    let fixed = split_complexity(source, &complexity_item("fsm_step")).expect("split fsm");
    assert!(fixed.contains("const SPLIT_SENTINEL"));
    assert!(fixed.contains("fn fsm_step_part1("));
}

#[test]
fn repaired_split_passes_bplus_strict() {
    let source = fsm_source();
    let fixed = super::super::repair_with_diagnostics(&source, &[complexity_item("fsm_step")]);
    let request = crate::verify_pool_types::VerifyRequest::new(
        CodeLanguage::BPlus,
        "src/fsm.bplus",
        &fixed,
    );
    let reward = crate::verify_pool::verify_one(&request);
    assert!(reward.passed, "{:?}\n{fixed}", reward.diagnostics);
}

#[test]
fn repaired_split_uses_global_const_in_oracle() {
    let source = fsm_source();
    let fixed = super::super::repair_with_diagnostics(&source, &[complexity_item("fsm_step")]);
    let tests = "test \"split_probe\" {\n    assert(fsm_step(current: 1, signal: 0) == (2 + 1) * 16 + 2)\n    assert(fsm_step(current: 2, signal: 1) == 0 * 16 + 4)\n}";
    let task = AgentTask::new(
        CodeLanguage::BPlus,
        "src/fsm.bplus",
        "fn fsm_step(current: i64, signal: i64) -> i64",
    )
    .with_test(tests);
    let reward = crate::iron_oracle::verify_task_reward(&task, &fixed);
    assert!(reward.passed, "{:?}\n{fixed}", reward.diagnostics);
}
