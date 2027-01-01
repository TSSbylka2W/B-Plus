use crate::iron_oracle::verify_task_reward;
use crate::neuro_agent::{AgentTask, QualityPolicy};
use crate::verify_pool_types::CodeLanguage;

#[test]
fn rust_oracle_accepts_compiling_deterministic_source() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/add.rs",
        "pub fn add(left: i64, right: i64) -> i64",
    );
    let source = "pub fn add(left: i64, right: i64) -> i64 {\n    left + right\n}\n";
    let reward = verify_task_reward(&task, source);
    assert!(reward.passed, "{:?}", reward.diagnostics);
}

#[test]
fn rust_oracle_rejects_type_error_with_rustc_code() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/add.rs",
        "pub fn add(left: i64, right: i64) -> i64",
    );
    let source = "pub fn add(left: i64, right: i64) -> i64 {\n    left + right\n}\n";
    let reward = verify_task_reward(&task, source);
    assert!(reward.passed, "{:?}", reward.diagnostics);
    let bad = "pub fn add(left: &str, right: &str) -> i64 {\n    left + right\n}\n";
    let task = AgentTask::with_test(
        AgentTask::new(
            CodeLanguage::Rust,
            "src/add.rs",
            "pub fn add(left: &str, right: &str) -> i64",
        ),
        "#[test]\nfn check() { let _ = crate::add(\"a\", \"b\"); }\n",
    );
    let reward = verify_task_reward(&task, bad);
    assert!(!reward.passed);
    assert!(
        reward
            .diagnostics
            .iter()
            .any(|item| item.code == "E0369" || item.code == "E0308"),
        "{:?}",
        reward.diagnostics
    );
}

#[test]
fn rust_oracle_rejects_failing_attached_test() {
    let task = AgentTask::with_test(
        AgentTask::new(
            CodeLanguage::Rust,
            "src/add.rs",
            "pub fn add(left: i64, right: i64) -> i64",
        ),
        "#[test]\nfn check() { assert_eq!(crate::add(2, 3), 2); }\n",
    );
    let source = "pub fn add(left: i64, right: i64) -> i64 {\n    left + right\n}\n";
    let reward = verify_task_reward(&task, source);
    assert!(!reward.passed);
    assert!(
        reward
            .diagnostics
            .iter()
            .any(|item| item.code == "E-ORACLE-TEST"),
        "{:?}",
        reward.diagnostics
    );
}

#[test]
fn bplus_oracle_runs_inline_tests() {
    let task = AgentTask::new(
        CodeLanguage::BPlus,
        "src/add.bplus",
        "fn add(left: i64, right: i64) -> i64",
    );
    let source = "fn add(left: i64, right: i64) -> i64 {\n    return left + right\n}\n";
    let reward = verify_task_reward(&task, source);
    assert!(reward.passed, "{:?}", reward.diagnostics);
    let failing = task.with_test("test \"bad\" {\n    assert(add(1, 1) == 3)\n}\n");
    let reward = verify_task_reward(&failing, source);
    assert!(!reward.passed);
    assert!(
        reward
            .diagnostics
            .iter()
            .any(|item| item.code == "E-ORACLE-TEST"),
        "{:?}",
        reward.diagnostics
    );
}

#[test]
fn partial_rust_oracle_reward_grades_passed_tests_and_names_failure() {
    let test = "#[test]\nfn check_ok_one() { assert_eq!(crate::add(1, 2), 3); }\n#[test]\nfn check_ok_two() { assert_eq!(crate::add(0, 0), 0); }\n#[test]\nfn check_fail_logic() { assert_eq!(crate::add(2, 3), 4); }\n";
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/add.rs",
        "pub fn add(left: i64, right: i64) -> i64",
    )
    .with_test(test);
    let source = "pub fn add(left: i64, right: i64) -> i64 {\n    left + right\n}\n";
    let reward = verify_task_reward(&task, source);
    assert!(!reward.passed);
    assert!(reward.progress_milli > 0, "{reward:?}");
    assert!(reward.value_milli > -500, "{reward:?}");
    assert!(reward.value_milli < 1000, "{reward:?}");
    let summary = reward.diagnostic_summary();
    assert!(summary.contains("check_fail_logic"), "{summary}");
    assert!(summary.contains("2/3 passed"), "{summary}");
}

#[test]
fn partial_bplus_oracle_reward_grades_passed_tests() {
    let source = "fn add(left: i64, right: i64) -> i64 {\n    return left + right\n}\n";
    let test = "test \"ok_case\" {\n    assert(add(1, 1) == 2)\n}\ntest \"bad_case\" {\n    assert(add(1, 1) == 3)\n}\n";
    let task = AgentTask::new(
        CodeLanguage::BPlus,
        "src/add.bplus",
        "fn add(left: i64, right: i64) -> i64",
    )
    .with_test(test);
    let reward = verify_task_reward(&task, source);
    assert!(!reward.passed);
    assert!(reward.progress_milli > 0, "{reward:?}");
    assert!(reward.value_milli > -500, "{reward:?}");
    let summary = reward.diagnostic_summary();
    assert!(summary.contains("bad_case"), "{summary}");
    assert!(summary.contains("1/2 passed"), "{summary}");
}

#[test]
fn asm_lint_flags_panic_alloc_simd_and_instructions() {
    let asm = ".text\nfoo:\n\tmov rax, %xmm0\n\tcall __rust_alloc\n\tcall core::panicking::panic_bounds_check\n\tret\n";
    let metrics = crate::verify_rust_quality::analyze_asm(asm);
    assert_eq!(metrics.instructions, 4);
    assert_eq!(metrics.alloc_calls, 1);
    assert_eq!(metrics.panic_calls, 1);
    assert_eq!(metrics.vector_instructions, 1);
    let policy = QualityPolicy::no_alloc()
        .with_simd()
        .with_max_instructions(2);
    let diagnostics = crate::verify_rust_quality::lint_asm(policy, &metrics, 10);
    assert!(
        diagnostics
            .iter()
            .any(|item| item.code == "E-QUALITY-ALLOC")
    );
    assert!(
        diagnostics
            .iter()
            .any(|item| item.code == "E-QUALITY-PANIC")
    );
    assert!(
        diagnostics
            .iter()
            .any(|item| item.code == "E-QUALITY-INSTR")
    );
}

#[test]
fn quality_oracle_enforces_zero_alloc_and_panic_lint() {
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/sum.rs",
        "pub fn sum(values: &[i64]) -> i64",
    )
    .with_quality(QualityPolicy::no_alloc());
    let good = "pub fn sum(values: &[i64]) -> i64 {\n    let mut total = 0i64;\n    for value in values {\n        total = total.wrapping_add(*value);\n    }\n    total\n}\n";
    let reward = verify_task_reward(&task, good);
    assert!(reward.passed, "{:?}", reward.diagnostics);
    let allocating = "pub fn sum(values: &[i64]) -> i64 {\n    let copy = values.to_vec();\n    let mut total = 0i64;\n    for value in copy {\n        total = total.wrapping_add(value);\n    }\n    total\n}\n";
    let reward = verify_task_reward(&task, allocating);
    assert!(!reward.passed);
    assert!(
        reward
            .diagnostics
            .iter()
            .any(|item| item.code == "E-QUALITY-ALLOC"),
        "{:?}",
        reward.diagnostics
    );
    let panicking_task = AgentTask::new(
        CodeLanguage::Rust,
        "src/sum.rs",
        "pub fn sum(values: &[i64]) -> i64",
    )
    .with_test("#[test]\nfn check() { assert_eq!(crate::sum(&[1, 2, 3]), 6); }\n")
    .with_quality(QualityPolicy::no_alloc());
    let panicking = "pub fn sum(values: &[i64]) -> i64 {\n    if values.len() == 3 {\n        return values[0] + values[1] + values[2];\n    }\n    values[0]\n}\n";
    let reward = verify_task_reward(&panicking_task, panicking);
    assert!(!reward.passed);
    assert!(
        reward
            .diagnostics
            .iter()
            .any(|item| item.code == "E-QUALITY-PANIC"),
        "{:?}",
        reward.diagnostics
    );
}
