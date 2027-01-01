use super::{AgentTask, EditMode, run_agent_task};
use crate::neuro_agent_edit::apply_edit;
use crate::neuro_agent_plan::plan_task;
use crate::verify_pool::CodeLanguage;
use std::fs;

fn temp_root(label: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("bpc-neuro-extra-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(root.join(".bpc"));
    root
}

#[test]
fn plan_sum_to_emits_boundary_guard_and_loop() {
    let mut task = AgentTask::new(
        CodeLanguage::BPlus,
        "src/sum_to.bplus",
        "fn sum_to(n: i64) -> i64",
    );
    task.task = Some("sum numbers from 1 to n; if n <= 0 return 0".to_owned());
    let plan = plan_task(&task, "");
    assert_eq!(plan.intent.label(), "sum_loop");
    assert!(plan.requires.require_loop);
    assert!(plan.requires.require_branch);
    assert!(plan.conditions.iter().any(|item| item == "if n <= 0"));
    assert!(
        plan.conditions
            .iter()
            .any(|item| item == "for index in 0..n")
    );
}

#[test]
fn agent_sum_to_bplus_emits_guard_loop_and_keeps_name() {
    let root = temp_root("sum-bplus");
    let mut task = AgentTask {
        batch: 4,
        iterations: 4,
        ..AgentTask::new(
            CodeLanguage::BPlus,
            "src/sum_to.bplus",
            "fn sum_to(n: i64) -> i64",
        )
    };
    task.task = Some("sum numbers from 1 to n; if n <= 0 return 0".to_owned());
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    assert!(outcome.semantic_passed, "semantic: {}", outcome.semantic);
    assert!(outcome.code.contains("fn sum_to(n: i64)"));
    assert!(outcome.code.contains("if n <= 0 {"));
    assert!(outcome.code.contains("return 0"));
    assert!(outcome.code.contains("for index in 0..n"));
    assert!(!outcome.code.contains("value_0"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn agent_sum_to_rust_emits_guard_and_loop() {
    let root = temp_root("sum-rust");
    let mut task = AgentTask {
        batch: 4,
        iterations: 4,
        ..AgentTask::new(
            CodeLanguage::Rust,
            "src/sum_to.rs",
            "pub fn sum_to(n: i64) -> i64",
        )
    };
    task.task = Some("sum numbers from 1 to n; if n <= 0 return 0".to_owned());
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    assert!(outcome.semantic_passed, "semantic: {}", outcome.semantic);
    assert!(outcome.code.contains("if n <= 0 {"));
    assert!(outcome.code.contains("for index in 0..n {"));
    assert!(!outcome.code.contains("value_0"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn agent_add_preserves_a_b_names_in_both_languages() {
    for (language, file) in [
        (CodeLanguage::BPlus, "src/add.bplus"),
        (CodeLanguage::Rust, "src/add.rs"),
    ] {
        let root = temp_root("add-names");
        let mut task = AgentTask {
            batch: 4,
            iterations: 2,
            ..AgentTask::new(language, file, "fn add(a: i64, b: i64) -> i64")
        };
        task.task = Some("add two numbers".to_owned());
        let outcome = run_agent_task(&root, &task).expect("agent");
        assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
        assert!(outcome.code.contains("(a: i64, b: i64)"));
        assert!(outcome.code.contains("a + b"));
        assert!(!outcome.code.contains("value_0"));
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn agent_appends_main_when_requested() {
    for (language, file, prompt) in [
        (
            CodeLanguage::Rust,
            "src/add.rs",
            "Include main that calls add(2, 3)",
        ),
        (
            CodeLanguage::BPlus,
            "src/add.bplus",
            "добавь main, вызови add(2, 3)",
        ),
    ] {
        let root = temp_root("with-main");
        let mut task = AgentTask {
            batch: 4,
            iterations: 2,
            ..AgentTask::new(language, file, "fn add(a: i64, b: i64) -> i64")
        };
        task.task = Some(prompt.to_owned());
        let outcome = run_agent_task(&root, &task).expect("agent");
        assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
        assert!(outcome.code.contains("fn main()"));
        assert!(outcome.code.contains("add(2, 3)"));
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn plan_builds_generic_ir_from_arbitrary_expression_and_rules() {
    let mut task = AgentTask::new(
        CodeLanguage::Rust,
        "src/weighted.rs",
        "pub fn weighted(a: i64, b: i64) -> i64",
    );
    task.task = Some(
        "let product = a * b; if a > b return product + a; otherwise return product - b".to_owned(),
    );
    let plan = plan_task(&task, "");
    assert!(plan.ir.explicit_rules > 0);
    assert!(plan.ir.has_program());
    assert_ne!(plan.ir.dataflow.len(), 0);
    assert!(plan.conditions.iter().any(|item| item == "if a > b"));
}

#[test]
fn plan_builds_ir_handler_syntax_variants() {
    let mut task = AgentTask::new(
        CodeLanguage::Rust,
        "src/max.rs",
        "pub fn max_of(a: i64, b: i64) -> i64",
    );
    task.task = Some("when a > b return a else return b".to_owned());
    let plan = plan_task(&task, "");
    assert!(plan.ir.explicit_rules > 0);
    assert!(plan.conditions.iter().any(|item| item == "if a > b"));
    assert_eq!(plan.ir.blocks.len(), 3);

    let mut dispatch = AgentTask::new(
        CodeLanguage::Rust,
        "src/dispatch.rs",
        "pub fn dispatch(mode: i64, a: i64, b: i64) -> i64",
    );
    dispatch.task = Some("match mode: 0 => a + b, 1 => a - b, otherwise => 0".to_owned());
    let plan = plan_task(&dispatch, "");
    assert!(plan.ir.explicit_rules > 0);
    assert!(plan.ir.blocks.len() >= 3);
    assert!(plan.conditions.iter().any(|item| item == "if mode == 0"));
}

#[test]
fn agent_generates_generic_ir_in_both_languages() {
    for (language, file) in [
        (CodeLanguage::Rust, "src/weighted.rs"),
        (CodeLanguage::BPlus, "src/weighted.bplus"),
    ] {
        let root = temp_root("ir-generic");
        let mut task = AgentTask {
            batch: 4,
            iterations: 2,
            ..AgentTask::new(language, file, "fn weighted(a: i64, b: i64) -> i64")
        };
        task.task = Some(
            "let product = a * b; if a > b return product + a; otherwise return product - b"
                .to_owned(),
        );
        let outcome = run_agent_task(&root, &task).expect("agent");
        assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
        assert!(
            outcome.code.contains("let product"),
            "lang={} code={} diagnostics={}",
            language.label(),
            outcome.code,
            outcome.diagnostics
        );
        assert!(outcome.code.contains("if a > b"));
        assert!(outcome.code.contains("product - b"));
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn agent_replaces_existing_function_and_preserves_module() {
    for (language, file, old, expected) in [
        (
            CodeLanguage::Rust,
            "src/edit.rs",
            "pub fn sum_values() -> i64 {\n    7\n}\n\npub fn add(a: i64, b: i64) -> i64 {\n    0\n}\n",
            "fn add(a: i64, b: i64) -> i64 {\n    a + b\n}",
        ),
        (
            CodeLanguage::BPlus,
            "src/edit.bplus",
            "fn sum_values() -> i64 {\n    return 7\n}\n\nfn add(a: i64, b: i64) -> i64 {\n    return 0\n}\n",
            "fn add(a: i64, b: i64) -> i64 {\n    return a + b\n}",
        ),
    ] {
        let root = temp_root("edit-replace");
        let path = root.join(file);
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(&path, old).expect("seed");
        let mut task = AgentTask {
            batch: 4,
            iterations: 2,
            ..AgentTask::new(language, file, "fn add(a: i64, b: i64) -> i64")
        };
        task.task = Some("return a + b".to_owned());
        task.edit_mode = EditMode::ReplaceFn;
        let outcome = run_agent_task(&root, &task).expect("agent");
        assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
        let written = fs::read_to_string(&path).expect("written");
        assert!(
            written.contains("fn sum_values() -> i64"),
            "lang={} written={written}",
            language.label()
        );
        assert!(
            written.contains('7'),
            "lang={} written={written}",
            language.label()
        );
        assert!(written.contains(expected), "written: {written}");
        assert_eq!(written.matches("fn add").count(), 1);
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn agent_inserts_function_and_preserves_existing_bytes() {
    let root = temp_root("edit-insert");
    let file = "src/insert.rs";
    let old = "pub fn helper() -> i64 {\n    7\n}\n";
    let path = root.join(file);
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    fs::write(&path, old).expect("seed");
    let mut task = AgentTask {
        batch: 4,
        iterations: 2,
        ..AgentTask::new(
            CodeLanguage::Rust,
            file,
            "pub fn add(a: i64, b: i64) -> i64",
        )
    };
    task.task = Some("return a + b".to_owned());
    task.edit_mode = EditMode::InsertFn;
    let outcome = run_agent_task(&root, &task).expect("agent");
    assert!(outcome.success, "diagnostics: {}", outcome.diagnostics);
    let written = fs::read_to_string(&path).expect("written");
    assert!(written.starts_with(old));
    assert!(written.contains("pub fn add(a: i64, b: i64) -> i64"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn patch_span_preserves_outside_bytes() {
    let old = "before\nold_call()\nafter\n";
    let start = u32::try_from(old.find("old_call").expect("start")).expect("u32");
    let end = start.saturating_add(8);
    let mut task = AgentTask::new(CodeLanguage::Rust, "src/patch.rs", "fn new_call()");
    task.edit_mode = EditMode::PatchSpan;
    task.patch_start = Some(start);
    task.patch_end = Some(end);
    let edited = apply_edit(old, &task, "fn new_call() {}\n");
    assert!(edited.starts_with("before\n"));
    assert!(edited.ends_with("\nafter\n"));
    assert!(edited.contains("fn new_call() {}"));
    assert!(!edited.contains("old_call"));
}
