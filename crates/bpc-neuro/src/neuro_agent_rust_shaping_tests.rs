use super::{bplus_progress, closeness_penalty, rust_shape, test_stage_bonus};
use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::{CodeLanguage, Reward, VerifyDiagnostic};

fn diag(code: &str, message: &str, start: u32, syntax: bool) -> VerifyDiagnostic {
    VerifyDiagnostic {
        code: code.to_owned(),
        message: message.to_owned(),
        start,
        end: start.saturating_add(1),
        penalty_milli: 0,
        syntax,
        progress_milli: 0,
    }
}

fn reward_with(items: Vec<VerifyDiagnostic>) -> Reward {
    let syntax_errors = items.iter().filter(|item| item.syntax).count();
    Reward {
        diagnostics: items,
        syntax_errors,
        ..Reward::default()
    }
}

fn rust_task() -> AgentTask {
    AgentTask::new(
        CodeLanguage::Rust,
        "src/shape.rs",
        "pub fn shape(a: i64) -> i64",
    )
}

#[test]
fn stages_rank_parse_below_type_below_borrow() {
    let task = rust_task();
    let parse = reward_with(vec![diag("E-SYNTAX", "expected `;`", 10, true)]);
    let type_error = reward_with(vec![diag("E0308", "mismatched types", 10, false)]);
    let borrow = reward_with(vec![diag("E0502", "cannot borrow", 10, false)]);
    let parsed = rust_shape(&task, &parse);
    let typed = rust_shape(&task, &type_error);
    let borrowed = rust_shape(&task, &borrow);
    assert!(!parsed.syntax_clean);
    assert!(typed.syntax_clean && !typed.typecheck_clean);
    assert!(borrowed.syntax_clean && borrowed.typecheck_clean);
    assert_eq!(parsed.bonus, 0);
    assert_eq!(typed.bonus, 60);
    assert_eq!(borrowed.bonus, 170);
}

#[test]
fn oracle_failures_gain_closeness_and_test_stage() {
    let reward = reward_with(vec![diag(
        "E-ORACLE-TEST",
        "rust tests failed: 1/2 passed; left: 22 right: 0",
        0,
        false,
    )]);
    assert_eq!(closeness_penalty(&reward), -22);
    assert_eq!(test_stage_bonus(&reward), 30);
}

#[test]
fn bplus_progress_prefers_deeper_and_cleaner_sources() {
    let task = AgentTask::new(
        CodeLanguage::BPlus,
        "src/progress.bplus",
        "fn progress(n: i64) -> i64",
    );
    let source = "fn progress(n: i64) -> i64 {\n    let a: i64 = n + 1\n    let b: i64 = a * 2\n    return b\n}\n";
    let shallow = reward_with(vec![diag("E-BPLUS", "error", 0, true)]);
    let deep = reward_with(vec![diag("E-BPLUS", "error", 40, false)]);
    let low = bplus_progress(&task, source, &shallow);
    let high = bplus_progress(&task, source, &deep);
    assert!(high > low);
    assert!(high <= 900);
}
