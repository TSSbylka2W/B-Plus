use crate::check_strict;
use bpc_parser::load_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn codes(source: &str) -> Vec<String> {
    let program = match load_program(source, "test.bplus") {
        Ok(program) => program,
        Err(diagnostics) => panic!("parse failed: {diagnostics:?}"),
    };
    let resolution = match resolve_program(&program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(&program, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("type check failed: {:?}", error.diagnostics()),
    };
    match check_strict(&program, &resolution, &checked, "test.bplus") {
        Ok(()) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    }
}

fn accepts(source: &str) {
    let found = codes(source);
    assert!(
        found.is_empty(),
        "expected clean check for `{source}`, got {found:?}"
    );
}

fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|code| code == expected),
        "expected {expected} for `{source}`, got {found:?}"
    );
}

#[test]
fn pipeline_pass_and_resource_budget_reports_e0426() {
    rejects(
        "pipeline P { pass apply { let buf: [9000]i64 } } fn main() { }",
        "E0426",
    );
    rejects(
        "pipeline P { resource out { let buf: [9000]i64 } } fn main() { }",
        "E0426",
    );
    accepts(
        "pipeline P { resource out { type = output format = \"rgba8\" } pass apply { dispatch(8, 8, 1) } } fn main() { }",
    );
}

#[test]
fn state_variables_enforce_static_ranges() {
    rejects(
        "state S { var count: i64[0..16] = 0 on go -> Self { count = 99 } } fire go fn main() { }",
        "E0445",
    );
    rejects(
        "state S { var count: i64[0..16] = 99 on go -> Self { } } fire go fn main() { }",
        "E0445",
    );
    rejects(
        "state S { var count: i64[0..16] = 0 on go -> Self { count += 1 } } fire go fn main() { }",
        "E0445",
    );
    accepts(
        "state S { var count: i64[0..16] = 0 on tick [count < 3] -> Self { count += 1 } } fire tick fn main() { }",
    );
}

#[test]
fn state_transitions_check_contracts_and_must_use() {
    rejects(
        "fn need(x: i64) requires(x > 0) { } state S { var count: i64[0..16] = 0 on go -> Self { need(0) } } fire go fn main() { }",
        "E0512",
    );
    rejects(
        "fn allowed(x: i64) -> bool requires(x > 0) { return true } state S { var count: i64[0..16] = 0 on go [allowed(0)] -> Self { } } fire go fn main() { }",
        "E0512",
    );
    rejects(
        "#[must_use] fn answer() -> i64 { return 7 } state S { on go -> Self { answer() } } fire go fn main() { }",
        "E0514",
    );
    accepts(
        "fn need(x: i64) requires(x > 0) { } state S { var count: i64[1..10] = 1 on go -> Self { need(count) } } fire go fn main() { }",
    );
}

#[test]
fn pipeline_passes_reject_transitive_allocation_e0513() {
    rejects(
        "fn inner() { let p: i64 = mem_alloc(8); if p == 0 { return } mem_free(p) } fn outer() { inner() } pipeline P { pass apply { outer() } } fn main() { }",
        "E0513",
    );
    accepts(
        "fn setup() { let p: i64 = mem_alloc(8); if p == 0 { return } mem_free(p) } pipeline P { resource out { setup() } pass apply { dispatch(8, 8, 1) } } fn main() { }",
    );
}

#[test]
fn forbid_unsafe_covers_state_and_pipeline() {
    rejects(
        "#![forbid(unsafe)] state S { var unsafe: i64 = 0 } fn main() { }",
        "E0515",
    );
    rejects(
        "#![forbid(unsafe)] pipeline P { pass apply { let unsafe: i64 = 1 } } fn main() { }",
        "E0515",
    );
}
