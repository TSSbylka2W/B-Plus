use super::{AgentTask, run_agent_task};
use crate::code_tokenizer::CodeTokenizer;
use crate::neuro_agent_plan::plan_task;
use crate::neuro_agent_semantic::{semantic_check, semantic_gate};
use crate::phase1::load_weights;
use crate::verify_pool::CodeLanguage;
use crate::verify_pool_types::Reward;
use std::fs;

fn temp_root(label: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "bpc-neuro-agent-{label}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

#[test]
fn agent_generates_verifies_writes_and_updates_vault() {
    let root = temp_root("rust");
    let task = AgentTask {
        batch: 6,
        iterations: 2,
        ..AgentTask::new(
            CodeLanguage::Rust,
            "src/add.rs",
            "pub fn add(left: i64, right: i64) -> i64",
        )
    };
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    assert_eq!(outcome.best_reward_milli, 1000);
    assert!(outcome.iterations >= 1);
    assert!(outcome.written_path.ends_with("add.rs"));
    let written = fs::read_to_string(root.join("src/add.rs")).expect("written");
    assert!(written.contains("fn add"));
    assert!(outcome.vault_update.applied);
    assert!(outcome.vault_update.inserted > 0);
    let (neurons, weights) = load_weights(&root).expect("weights");
    assert!(neurons > 0);
    assert_eq!(weights.len(), neurons * neurons);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn agent_repairs_style_errors_across_iterations() {
    let root = temp_root("bplus");
    let task = AgentTask {
        batch: 4,
        iterations: 4,
        ..AgentTask::new(
            CodeLanguage::BPlus,
            "src/sum.bplus",
            "fn sum(a: i64, b: i64) -> i64",
        )
    };
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    assert_eq!(outcome.best_reward_milli, 1000);
    assert!(outcome.code.contains("(a: i64, b: i64)"));
    assert!(!outcome.code.contains("value_0"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn agent_verifies_attached_test() {
    let root = temp_root("test");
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
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    let _ = fs::remove_dir_all(&root);
}

fn classify_task(language: CodeLanguage, file: &str) -> AgentTask {
    AgentTask {
        batch: 4,
        iterations: 2,
        ..AgentTask::new(language, file, "fn classify(input: i64) -> i64")
    }
}

#[test]
fn plan_extracts_classify_labels_and_constants() {
    let mut task = classify_task(CodeLanguage::BPlus, "src/classify.bplus");
    task.task = Some(
        "Return -1 if negative, 0 if zero, 1 if below threshold 10, otherwise 2".to_owned(),
    );
    let plan = plan_task(&task, "vault strict neighbor rule");
    assert_eq!(plan.intent.label(), "classify");
    assert_eq!(plan.labels, vec![-1, 0, 1, 2]);
    assert!(plan.requires.require_branch);
    assert!(plan.requires.require_const);
    assert!(plan.constants.iter().any(|item| item == "THRESHOLD_0=10"));
    assert!(plan
        .conditions
        .iter()
        .any(|item| item == "if input < THRESHOLD_0"));
    assert!(plan
        .conditions
        .iter()
        .any(|item| item == "if input < 0"));
    assert!(plan
        .conditions
        .iter()
        .any(|item| item == "if input == 0"));
    assert_ne!(plan.vault_query, "");
    assert!(plan.entities.iter().any(|item| item == "vault_context_loaded"));
}

#[test]
fn semantic_gate_rejects_unrelated_addition() {
    let mut task = classify_task(CodeLanguage::Rust, "src/classify.rs");
    task.task = Some(
        "Return -1 if negative, 0 if zero, 1 if below threshold 10, otherwise 2".to_owned(),
    );
    let plan = plan_task(&task, "");
    let source = "fn classify(input: i64) -> i64 {\n    return input + input + input\n}\n";
    assert_ne!(semantic_check(&plan, source), Vec::new());
    let gated = semantic_gate(&plan, source, &Reward::passed());
    assert!(!gated.passed);
    assert!(gated.value_milli < 1000);
    assert_eq!(
        gated.diagnostics.first().map(|item| item.code.as_str()),
        Some("E-SEM")
    );
}

#[test]
fn agent_generates_multiline_bplus_branches_with_trace() {
    let root = temp_root("classify-bplus");
    let mut task = classify_task(CodeLanguage::BPlus, "src/classify.bplus");
    task.task = Some(
        "Return -1 if negative, 0 if zero, 1 if below threshold 10, otherwise 2".to_owned(),
    );
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    assert_eq!(outcome.best_reward_milli, 1000);
    assert!(outcome.semantic_passed);
    assert!(outcome.code.contains("const THRESHOLD_0: i64 = 10"));
    assert!(outcome.code.contains("< 0"));
    assert!(outcome.code.contains("== 0"));
    assert!(outcome.code.contains("< THRESHOLD_0"));
    assert!(outcome.code.contains("return 2"));
    assert!(!outcome.code.contains("else"));
    assert_ne!(outcome.vault_query, "");
    assert!(outcome.vault_nodes >= 1);
    assert!(outcome.plan.iter().any(|item| item.contains("intent=classify")));
    assert!(outcome
        .trace
        .iter()
        .any(|item| item.starts_with("QueryVault")));
    assert!(outcome.trace.iter().any(|item| item.starts_with("Plan")));
    assert!(outcome.trace.iter().any(|item| item.starts_with("CodeGen")));
    assert!(outcome.trace.iter().any(|item| item.starts_with("Verify")));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn agent_generates_multiline_rust_branches() {
    let root = temp_root("classify-rust");
    let mut task = classify_task(CodeLanguage::Rust, "src/classify.rs");
    task.task = Some(
        "Return -1 if negative, 0 if zero, 1 if below threshold 10, otherwise 2".to_owned(),
    );
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    assert!(outcome.semantic_passed);
    assert!(outcome.code.contains("const THRESHOLD_0: i64 = 10;"));
    assert!(outcome.code.contains("input < 0"));
    assert!(outcome.code.contains("input == 0"));
    assert!(outcome.code.contains("input < THRESHOLD_0"));
    assert!(outcome.code.contains('2'));
    assert!(outcome.code.contains("if ") || outcome.code.contains("match "));
    assert!(!outcome.code.contains("else"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn agent_generates_loop_with_rounds_constant() {
    let root = temp_root("loop-bplus");
    let task = AgentTask {
        batch: 4,
        iterations: 2,
        task: Some("Use a for loop over 4 rounds to accumulate value".to_owned()),
        ..AgentTask::new(
            CodeLanguage::BPlus,
            "src/rounds.bplus",
            "fn accumulate(input: i64) -> i64",
        )
    };
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    assert!(outcome.semantic_passed);
    assert!(outcome.code.contains("const ROUNDS_0: i64 = 4"));
    assert!(outcome.code.contains("for "));
    assert!(outcome.code.contains("total +="));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn tokenizer_encodes_agent_context() {
    let tokenizer = CodeTokenizer::seeded();
    let ids = tokenizer.encode("pub fn add(left: i64, right: i64) -> i64 { left + right }");
    assert!(ids.len() > 8);
}

#[test]
fn plan_clamp_uses_parameter_bounds_and_guard() {
    let mut task = AgentTask::new(
        CodeLanguage::BPlus,
        "src/clamp.bplus",
        "fn clamp_value(raw: i64, min_val: i64, max_val: i64) -> i64",
    );
    task.task = Some(
        "ограничить raw диапазоном от min_val до max_val; если min_val > max_val, вернуть min_val"
            .to_owned(),
    );
    let plan = plan_task(&task, "");
    assert_eq!(plan.intent.label(), "clamp");
    assert_eq!(plan.constants.len(), 0);
    assert_eq!(plan.low_expr, "min_val");
    assert_eq!(plan.high_expr, "max_val");
    assert!(plan.conditions.iter().any(|item| item == "if min_val > max_val"));
    assert!(plan.conditions.iter().any(|item| item == "if raw < min_val"));
    assert!(plan.conditions.iter().any(|item| item == "if raw > max_val"));
}

#[test]
fn agent_clamp_uses_parameters_and_offers_multiple_candidates() {
    let root = temp_root("clamp-bplus");
    let mut task = AgentTask {
        batch: 4,
        iterations: 8,
        ..AgentTask::new(
            CodeLanguage::BPlus,
            "src/clamp.bplus",
            "fn clamp_value(raw: i64, min_val: i64, max_val: i64) -> i64",
        )
    };
    task.task = Some(
        "ограничить raw диапазоном от min_val до max_val; если min_val > max_val, вернуть min_val"
            .to_owned(),
    );
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    assert!(outcome.semantic_passed);
    assert!(outcome.code.contains("min_val > max_val"));
    assert!(outcome.code.contains("raw < min_val"));
    assert!(outcome.code.contains("raw > max_val"));
    assert!(outcome.code.contains("return min_val"));
    assert!(!outcome.code.contains("MIN_VALUE"));
    assert_eq!(outcome.iterations, 1);
    assert!(outcome
        .trace
        .iter()
        .any(|item| item.starts_with("CodeGen") && item.contains("candidates=2")));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn agent_clamp_rust_uses_parameters() {
    let root = temp_root("clamp-rust");
    let mut task = AgentTask {
        batch: 4,
        iterations: 8,
        ..AgentTask::new(
            CodeLanguage::Rust,
            "src/clamp.rs",
            "pub fn clamp_value(raw: i64, min_val: i64, max_val: i64) -> i64",
        )
    };
    task.task = Some(
        "clamp raw between min_val and max_val; if min_val > max_val return min_val".to_owned(),
    );
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    assert!(outcome.semantic_passed);
    assert!(outcome.code.contains("min_val > max_val"));
    assert!(outcome.code.contains("raw < min_val"));
    assert!(outcome.code.contains("raw > max_val"));
    assert!(!outcome.code.contains("MIN_VALUE"));
    assert_eq!(outcome.iterations, 1);
    let _ = fs::remove_dir_all(&root);
}
