use crate::check_strict;
use bpc_parser::{load_program, parse_program};
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn evaluate(program: &bpc_parser::ast::Program) -> Vec<String> {
    let resolution = match resolve_program(program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => {
            let found = error.diagnostics();
            panic!("resolve failed: {found:?}")
        }
    };
    let checked = match check_program(program, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => {
            let found = error.diagnostics();
            panic!("type check failed: {found:?}")
        }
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
        Err(error) => {
            let found = error.diagnostics();
            panic!("parse failed: {found:?}")
        }
    }
}

fn loaded_codes(source: &str) -> Vec<String> {
    match load_program(source, "test.bplus") {
        Ok(program) => evaluate(&program),
        Err(error) => panic!("load failed: {error:?}"),
    }
}

fn accepts(source: &str) {
    let found = codes(source);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

fn loaded_accepts(source: &str) {
    let found = loaded_codes(source);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

fn loaded_rejects(source: &str, expected: &str) {
    let found = loaded_codes(source);
    assert!(
        found.iter().any(|line| line.starts_with(expected)),
        "expected {expected}, got {found:?}"
    );
}

#[test]
fn guard_narrows_index_bounds_after_early_return() {
    accepts(
        "fn at(xs: [3]i64, i: i64) -> i64 { \
         guard (i >= 0 && i < len(xs)) else { return -1 } return xs[i] } \
         fn main() { let xs: [3]i64 = [1, 2, 3]; print_i64(at(xs, 1)) }",
    );
}

#[test]
fn guard_narrows_divisor_and_length_preconditions() {
    accepts(
        "fn div(a: i64, b: i64) -> i64 { guard (b != 0) else { return 0 } return a / b } \
         fn head(xs: [2]i64) -> i64 { guard (len(xs) > 0) else { return 0 } return xs[0] } \
         fn main() { print_i64(div(8, 2) + head([4, 5])) }",
    );
}

#[test]
fn guard_without_return_does_not_silently_accept_bad_bounds() {
    let found = codes(
        "fn at(xs: [3]i64, i: i64) -> i64 { \
         guard (i >= 0) else { return -1 } return xs[i] } \
         fn main() { print_i64(at([1, 2, 3], 1)) }",
    );
    assert!(
        found.iter().any(|line| line.starts_with("E0411")),
        "{found:?}"
    );
}

#[test]
fn local_let_infers_types_from_literals_calls_and_arrays() {
    accepts(
        "struct Pair { a: i64 b: i64 } \
         fn make(x: i64) -> Pair { let p = Pair { a: x b: x + 1 } return p } \
         fn main() { \
            let n = 41; \
            let s = \"ok\"; \
            let xs = [1, 2, 3]; \
            let p = make(n); \
            let q = Pair { a: p.a, b: xs[2] }; \
            let total = q.a + q.b + len(xs); \
            print_i64(total); \
            print_bool(s == \"ok\") \
         }",
    );
}

#[test]
fn lock_guard_releases_on_normal_and_early_return_paths() {
    loaded_accepts(
        "fn work(m: i64, flag: i64) -> i64 { \
            let _g = lock_guard(m); \
            if flag > 0 { return 7 } \
            return 3 \
         } \
         fn main() { let m: i64 = 0; print_i64(work(m, 1)) }",
    );
}

#[test]
fn lock_guard_enforces_rank_order_through_desugared_lock() {
    loaded_rejects(
        "var A: i64 = 0 var B: i64 = 0 \
         fn main() { \
            mutex_rank(A, 1); mutex_rank(B, 2); \
            let _gb = lock_guard(B); \
            let _ga = lock_guard(A); \
            print_i64(0) \
         }",
        "E0453",
    );
    loaded_accepts(
        "var A: i64 = 0 var B: i64 = 0 \
         fn main() { \
            mutex_rank(A, 1); mutex_rank(B, 2); \
            let _ga = lock_guard(A); \
            let _gb = lock_guard(B); \
            print_i64(0) \
         }",
    );
}

#[test]
fn lock_guard_unlocks_before_loop_break_and_continue() {
    loaded_accepts(
        "fn process(m: i64) -> i64 { \
            var i: i64 = 0; \
            while i < 4 { \
                let _g = lock_guard(m); \
                i += 1; \
                if i == 2 { continue } \
                if i == 3 { break } \
            } \
            return i \
         } \
         fn main() { print_i64(process(0)) }",
    );
}
