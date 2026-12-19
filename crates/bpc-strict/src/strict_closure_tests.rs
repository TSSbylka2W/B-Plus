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

#[test]
fn typed_closures_lift_to_stack_functions() {
    accepts(
        "fn apply(f: fn(i64) -> i64, x: i64) -> i64 { return f(x) } \
         fn main() { \
             let inc: fn(i64) -> i64 = |x: i64| x + 1 \
             let zero: fn() -> i64 = || 0 \
             print_i64(apply(inc, 41)); print_i64(zero()) \
         }",
    );
    accepts(
        "fn apply(f: fn(i64) -> i64, x: i64) -> i64 { return f(x) } \
         fn main() { let dbl: fn(i64) -> i64 = |x: i64| -> i64 { return x * 2 }; print_i64(apply(dbl, 21)) }",
    );
}

#[test]
fn closure_stack_frame_obeys_hard_budget() {
    accepts(
        "fn main() { let small: fn() -> i64 = || -> i64 { let buf: [64]i64; return 0 }; print_i64(small()) }",
    );
    let found = codes(
        "fn main() { let huge: fn() -> i64 = || -> i64 { let buf: [9000]i64; return 0 }; print_i64(huge()) }",
    );
    assert!(
        found.iter().any(|line| line.starts_with("E0426")),
        "expected E0426, got {found:?}"
    );
}

#[test]
fn closures_transfer_to_threads_without_heap_capture() {
    accepts(
        "fn main() { \
             let task: fn() -> i64 = || 7 \
             let t: i64 = thread_spawn(task, 0) \
             let r: i64 = thread_join(t) \
             print_i64(r) \
         }",
    );
}

#[test]
fn thread_spawn_requires_send_values() {
    accepts(
        "fn work(x: i64) -> i64 { return x + 1 } \
         fn main() { let t: i64 = thread_spawn(work, 41); print_i64(thread_join(t)) }",
    );
    accepts(
        "fn peek(p: &i64) -> i64 { return *p } \
         fn main() { var x: i64 = 7; let t: i64 = thread_spawn(peek, &x); let j: i64 = thread_join(t); print_i64(j + x) }",
    );
    let raw = codes(
        "fn work(p: i64) -> i64 { return p } \
         fn main() { var x: i64 = 1; let p: *i64 = (&mut x) as *i64; let t: i64 = thread_spawn(work, p); print_i64(thread_join(t)) }",
    );
    assert!(
        raw.iter().any(|line| line.starts_with("E0436")),
        "expected E0436 for raw pointer send, got {raw:?}"
    );
    let mutable = codes(
        "fn bump(p: &mut i64) -> i64 { return 0 } \
         fn main() { var x: i64 = 1; let t: i64 = thread_spawn(bump, &mut x); print_i64(thread_join(t)) }",
    );
    assert!(
        mutable.iter().any(|line| line.starts_with("E0436")),
        "expected E0436 for mutable reference send, got {mutable:?}"
    );
}

#[test]
fn closure_capture_is_rejected() {
    let program = load(
        "fn main() { var captured: i64 = 5; let f: fn() -> i64 = || captured; print_i64(f()) }",
    );
    let result = resolve_program(&program, "test.bplus");
    assert!(result.is_err(), "captures must not be silently allocated");
}
