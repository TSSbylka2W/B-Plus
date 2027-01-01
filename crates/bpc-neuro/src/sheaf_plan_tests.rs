use super::analyze;
use crate::project_dag::decompose_task;
use crate::verify_pool_types::CodeLanguage;

#[test]
fn glues_compatible_module_contracts() {
    let dag = decompose_task(
        "module a: f(x: i64) -> i64: return x\nmodule b: g(x: i64) -> i64: return f(x) depends on a",
        CodeLanguage::Rust,
    );
    let plan = analyze(&dag);
    assert!(plan.consistent(), "{:?}", plan.errors);
    assert_eq!(plan.edges.len(), 1);
    assert!(plan.summary().contains("edges=1"));
}

#[test]
fn rejects_missing_overlap_and_arity_mismatch() {
    let missing = decompose_task(
        "module a: f(x: i64) -> i64: return x\nmodule b: g(x: i64) -> i64: return f(x)",
        CodeLanguage::Rust,
    );
    let missing_plan = analyze(&missing);
    assert!(
        missing_plan
            .errors
            .iter()
            .any(|item| item.contains("without dependency overlap")),
        "{:?}",
        missing_plan.errors
    );
    let arity = decompose_task(
        "module a: f(x: i64) -> i64: return x\nmodule b: g(x: i64) -> i64: return f(x, x) depends on a",
        CodeLanguage::Rust,
    );
    let arity_plan = analyze(&arity);
    assert!(
        arity_plan
            .errors
            .iter()
            .any(|item| item.contains("expects 1")),
        "{:?}",
        arity_plan.errors
    );
}
