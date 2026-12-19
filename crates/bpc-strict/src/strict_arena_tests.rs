use crate::check_strict;
use bpc_parser::load_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn load(source: &str) -> bpc_parser::ast::Program {
    match load_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("load failed: {error:?}"),
    }
}

fn codes(source: &str) -> Vec<String> {
    let program = load(source);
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
        found.iter().any(|line| line.starts_with(expected)),
        "expected {expected}, got {found:?}"
    );
}

const ARENA_BODY: &str = "let a: Arena<64> = arena_new() \
     let p: *u8 = arena_alloc(&mut a, 8) \
     p[0] = 1 \
     p[1] = 2 \
     print_i64(p[0] as i64 + p[1] as i64)";

#[test]
fn arena_stack_allocation_is_accepted() {
    accepts(&format!("fn main() {{ {ARENA_BODY} }}"));
}

#[test]
fn arena_allocations_stay_within_fixed_budget() {
    accepts(
        "fn main() { \
             let a: Arena<65536> = arena_new() \
             let p: *u8 = arena_alloc(&mut a, 8) \
             p[0] = 7 \
             print_i64(p[0] as i64) \
         }",
    );
    rejects(
        "fn main() { \
             let a: Arena<100000> = arena_new() \
             let p: *u8 = arena_alloc(&mut a, 8) \
             p[0] = 7 \
             print_i64(p[0] as i64) \
         }",
        "E0442",
    );
    rejects(
        "fn main() { \
             let a: Arena<0> = arena_new() \
             let p: *u8 = arena_alloc(&mut a, 8) \
             print_i64(p[0] as i64) \
         }",
        "E0442",
    );
}

#[test]
fn arena_pointer_cannot_escape_by_return() {
    rejects(
        "fn leak() -> *u8 { \
             let a: Arena<64> = arena_new() \
             return arena_alloc(&mut a, 8) \
         } \
         fn main() { let p: *u8 = leak(); print_bool(p == null) }",
        "E0441",
    );
}

#[test]
fn arena_pointer_cannot_escape_to_global_or_aggregate() {
    rejects(
        "var G: *u8 = null \
         fn main() { \
             let a: Arena<64> = arena_new() \
             G = arena_alloc(&mut a, 8) \
         }",
        "E0441",
    );
    rejects(
        "fn main() { \
             let a: Arena<64> = arena_new() \
             let arr: [1]*u8 = [arena_alloc(&mut a, 8)] \
             print_bool(arr[0] == null) \
         }",
        "E0441",
    );
    rejects(
        "fn main() { \
             let a: Arena<64> = arena_new() \
             let p: *u8 = arena_alloc(&mut a, 8) \
             let arr: [1]*u8 = [p] \
             print_bool(arr[0] == null) \
         }",
        "E0441",
    );
}

#[test]
fn arena_pointer_cannot_escape_to_thread() {
    rejects(
        "fn use_ptr(p: *u8) -> i64 { return p[0] as i64 } \
         fn main() { \
             let a: Arena<64> = arena_new() \
             let p: *u8 = arena_alloc(&mut a, 8) \
             let t: i64 = thread_spawn(use_ptr, p as i64) \
             let r: i64 = thread_join(t) \
             print_i64(r) \
         }",
        "E0441",
    );
}
