use crate::check_strict;
use bpc_parser::load_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn codes(source: &str) -> Vec<String> {
    let program = match load_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("load failed: {error:?}"),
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
            .map(|diagnostic| format!("{}: {}", diagnostic.id(), diagnostic.message()))
            .collect(),
    }
}

fn accepts(source: &str) {
    let found = codes(source);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|code| code.starts_with(expected)),
        "expected {expected}, got {found:?}"
    );
}

#[test]
fn proves_difference_bounds_from_ordered_comparison() {
    accepts(
        "fn diff(a: i64[0..100], b: i64[0..100]) -> i64[0..100] {
            if a < b { return b - a }
            return 0
        }
        fn main() { print_i64(diff(3, 9)) }",
    );
    accepts(
        "fn reverse(a: i64[0..100], b: i64[0..100]) -> i64[-100..1] {
            if a < b { return a - b }
            return 0
        }
        fn main() { print_i64(reverse(3, 9)) }",
    );
}

#[test]
fn relation_is_dropped_after_assignment() {
    rejects(
        "fn stale(a: i64[0..100], b: i64[0..100]) -> i64[0..100] {
            var x: i64 = a
            if x < b { x = 90; return b - x }
            return 0
        }
        fn main() { print_i64(stale(3, 9)) }",
        "E0445",
    );
}

#[test]
fn disjunction_does_not_keep_branch_local_relation() {
    rejects(
        "fn mixed(a: i64[0..100], b: i64[0..100]) -> i64[0..100] {
            var ok: bool = a < b
            if ok { return b - a }
            return 0
        }
        fn main() { print_i64(mixed(3, 9)) }",
        "E0445",
    );
}
