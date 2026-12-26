use crate::check_strict;
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn codes(source: &str) -> Vec<String> {
    let program = match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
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
fn discarded_boolean_results_are_rejected() {
    rejects("fn main() { 1 == 2 }", "E0424");
    accepts("fn main() { let same: bool = 1 == 2; if same { print_i64(1) } }");
    accepts("fn main() { if 1 == 2 { print_i64(1) } }");
}

#[test]
fn recursion_without_a_budget_is_rejected() {
    rejects(
        "fn fib(n: i64) -> i64 { if n <= 1 { return n; } return fib(n - 1) + fib(n - 2); } fn main() { }",
        "E0425",
    );
    rejects(
        "fn a(n: i64) -> i64 { if n <= 0 { return 0; } return b(n - 1); } fn b(n: i64) -> i64 { if n <= 0 { return 0; } return a(n - 1); } fn main() { }",
        "E0425",
    );
    accepts(
        "fn fib(n: i64) -> i64 { if n <= 1 { return n; } var a: i64 = 0; var b: i64 = 1; var i: i64 = 2; while i <= n { let next: i64 = a + b; a = b; b = next; i += 1; } return b; } fn main() { print_i64(fib(10)); }",
    );
}

#[test]
fn bounded_depth_attribute_allows_recursion() {
    accepts(
        "#[depth(64)] fn rec(n: i64) -> i64 { if n <= 0 { return 0 } return rec(n - 1) } fn main() { }",
    );
    accepts(
        "#[depth(8)] fn a(n: i64) -> i64 { if n <= 0 { return 0 } return b(n - 1) } #[depth(8)] fn b(n: i64) -> i64 { if n <= 0 { return 0 } return a(n - 1) } fn main() { }",
    );
    rejects(
        "#[depth(0)] fn rec(n: i64) -> i64 { if n <= 0 { return 0 } return rec(n - 1) } fn main() { }",
        "E0425",
    );
    rejects(
        "#[depth] fn rec(n: i64) -> i64 { if n <= 0 { return 0 } return rec(n - 1) } fn main() { }",
        "E0425",
    );
    rejects(
        "#[depth(5000)] fn rec(n: i64) -> i64 { if n <= 0 { return 0 } return rec(n - 1) } fn main() { }",
        "E0425",
    );
}

#[test]
fn unconditioned_loops_are_rejected() {
    rejects("fn main() { loop { print_i64(1) } }", "E0425");
    rejects("fn main() { while true { print_i64(1) } }", "E0425");
    accepts("fn main() { loop { break } }");
    accepts("fn main() { var i: i64 = 0; while i < 3 { i += 1; } }");
}

fn zeros(count: usize) -> String {
    let mut literal = String::from("[");
    for index in 0..count {
        if index > 0 {
            literal.push_str(", ");
        }
        literal.push('0');
    }
    literal.push(']');
    literal
}

#[test]
fn oversized_stack_frames_are_rejected() {
    rejects("fn f() { let big: [9000]i64 } fn main() { }", "E0426");
    rejects(
        "struct Big { data: [9000]i64 } fn f(b: Big) { } fn main() { }",
        "E0426",
    );
    rejects(
        &format!("fn main() {{ let n: i64 = len({}) }}", zeros(9000)),
        "E0426",
    );
    rejects(
        &format!(
            "struct Big {{ data: [9000]i64 }} fn consume(b: Big) {{ }} fn main() {{ consume(Big {{ data: {} }}) }}",
            zeros(9000)
        ),
        "E0426",
    );
    rejects(
        &format!(
            "var G: [9000]i64 = {} fn get(p: &[9000]i64) -> [9000]i64 {{ return *p }} fn main() {{ get(&G) }}",
            zeros(9000)
        ),
        "E0426",
    );
    accepts("fn main() { let small: [8]i64 = [0, 0, 0, 0, 0, 0, 0, 0]; print_i64(small[0]); }");
}

#[test]
fn abort_builtins_are_rejected_in_total_functions() {
    accepts("fn main() { let ok: bool = true; assert(ok) }");
    rejects(
        "#[total] fn check(ok: bool) { assert(ok) } fn main() { let ok: bool = true; check(ok) }",
        "E0427",
    );
}

#[test]
fn stack_limit_attribute_sets_custom_frame_budget() {
    accepts("#[stack_limit(8192)] fn isr() { let buf: [1024]i64 } fn main() { }");
    rejects(
        "#[stack_limit(8192)] fn isr() { let buf: [1025]i64 } fn main() { }",
        "E0426",
    );
    accepts("fn main() { let buf: [1024]i64 }");
    rejects(
        "#[stack_limit(4096)] fn isr() { let buf: [513]i64 } fn main() { }",
        "E0426",
    );
    rejects("#[stack_limit(0)] fn isr() { } fn main() { }", "E0452");
    rejects("#[stack_limit(70000)] fn isr() { } fn main() { }", "E0452");
    rejects("#[stack_limit] fn isr() { } fn main() { }", "E0452");
    rejects(
        "#[stack_limit(4096)] #[stack_limit(8192)] fn isr() { } fn main() { }",
        "E0452",
    );
}
