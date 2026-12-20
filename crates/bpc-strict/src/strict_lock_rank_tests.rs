use crate::check_strict;
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn evaluate(program: &bpc_parser::ast::Program) -> Vec<String> {
    let resolution = match resolve_program(program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(program, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("type check failed: {:?}", error.diagnostics()),
    };
    match check_strict(program, &resolution, &checked, "test.bplus") {
        Ok(()) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| format!("{}: {}", diagnostic.id(), diagnostic.message()))
            .collect(),
    }
}

fn codes(source: &str) -> Vec<String> {
    match parse_program(source, "test.bplus") {
        Ok(program) => evaluate(&program),
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}

fn accepts(source: &str) {
    let found = codes(source);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|line| line.starts_with(expected)),
        "expected {expected}, got {found:?}"
    );
}

#[test]
fn ranked_locks_must_be_acquired_in_increasing_order() {
    let ab_ba = "var A: i64 = 0 var B: i64 = 0 \
        fn main() { mutex_rank(A, 1); mutex_rank(B, 2); \
        mutex_lock(B); mutex_lock(A); mutex_unlock(A); mutex_unlock(B) }";
    rejects(ab_ba, "E0453");
    let ordered = "var A: i64 = 0 var B: i64 = 0 \
        fn main() { mutex_rank(A, 1); mutex_rank(B, 2); \
        mutex_lock(A); mutex_lock(B); mutex_unlock(B); mutex_unlock(A) }";
    accepts(ordered);
}

#[test]
fn equal_ranks_and_reverse_order_are_rejected() {
    let equal = "var A: i64 = 0 var B: i64 = 0 \
        fn main() { mutex_rank(A, 5); mutex_rank(B, 5); \
        mutex_lock(A); mutex_lock(B); mutex_unlock(B); mutex_unlock(A) }";
    rejects(equal, "E0453");
    let reverse = "var A: i64 = 0 var B: i64 = 0 \
        fn main() { mutex_rank(A, 9); mutex_rank(B, 2); \
        mutex_lock(A); mutex_lock(B); mutex_unlock(B); mutex_unlock(A) }";
    rejects(reverse, "E0453");
}

#[test]
fn rank_declarations_must_be_valid_and_consistent() {
    rejects(
        "var A: i64 = 0 fn main() { mutex_rank(A, -1); mutex_lock(A); mutex_unlock(A) }",
        "E0453",
    );
    rejects(
        "var A: i64 = 0 fn main() { let n: i64 = 2; mutex_rank(A, n); \
         mutex_lock(A); mutex_unlock(A) }",
        "E0453",
    );
    rejects(
        "var A: i64 = 0 fn setup() { mutex_rank(A, 1); mutex_rank(A, 2); } \
         fn main() { setup() }",
        "E0453",
    );
    rejects(
        "var A: i64 = 0 fn main() { mutex_rank(0, 1); mutex_lock(A); mutex_unlock(A) }",
        "E0453",
    );
}

#[test]
fn ranked_and_unranked_mixes_are_unproven() {
    let ranked_then_unranked = "var A: i64 = 0 var B: i64 = 0 \
        fn main() { mutex_rank(A, 1); mutex_lock(A); mutex_lock(B); \
        mutex_unlock(B); mutex_unlock(A) }";
    rejects(ranked_then_unranked, "E0453");
    let unranked_then_ranked = "var A: i64 = 0 var B: i64 = 0 \
        fn main() { mutex_rank(B, 2); mutex_lock(A); mutex_lock(B); \
        mutex_unlock(B); mutex_unlock(A) }";
    rejects(unranked_then_ranked, "E0453");
    let legacy_unranked = "var A: i64 = 0 var B: i64 = 0 \
        fn main() { mutex_lock(A); mutex_lock(B); mutex_unlock(B); mutex_unlock(A) }";
    accepts(legacy_unranked);
}

#[test]
fn rank_declarations_apply_across_functions() {
    let source = "var A: i64 = 0 var B: i64 = 0 \
        fn setup(cap: Global) { mutex_rank(A, 1); mutex_rank(B, 2) } \
        fn worker(cap: Global) { mutex_lock(B); mutex_lock(A); mutex_unlock(A); mutex_unlock(B) } \
        fn main() { setup(cap_global()); worker(cap_global()) }";
    rejects(source, "E0453");
    let ordered = "var A: i64 = 0 var B: i64 = 0 \
        fn setup(cap: Global) { mutex_rank(A, 1); mutex_rank(B, 2) } \
        fn worker(cap: Global) { mutex_lock(A); mutex_lock(B); mutex_unlock(B); mutex_unlock(A) } \
        fn main() { setup(cap_global()); worker(cap_global()) }";
    accepts(ordered);
}
