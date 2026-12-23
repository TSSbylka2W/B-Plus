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
            .map(|diagnostic| diagnostic.id().to_owned())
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
        found.iter().any(|code| code == expected),
        "expected {expected}, got {found:?}"
    );
}

#[test]
fn rejects_definitely_zero_float_divisors() {
    rejects(
        "fn main() { let x: f64 = 1.0 / 0.0; print_i64(x as i64) }",
        "E0412",
    );
    accepts("fn main() { let x: f64 = 7.5; let y: f64 = 2.0; print_i64((x / y) as i64) }");
}

#[test]
fn accepts_valid_nbody_style_float_arithmetic() {
    accepts(
        "fn advance_body(x: f64, v: f64, dt: f64) -> f64 {\n\
        let distance: f64 = x * x + 1.0\n\
        let force: f64 = 1.0 / distance\n\
        return v + force * dt\n\
        }\n\
        fn main() { print_i64(advance_body(2.0, 0.5, 0.1) as i64) }",
    );
}

#[test]
fn rejects_total_integer_overflow() {
    rejects(
        "#[total] fn bump(x: i64) -> i64 { return x + 1 } fn main() { }",
        "E0446",
    );
    accepts(
        "#[total] fn bump(x: i64) -> i64 { if x < 100 { return x + 1 } return x } fn main() { }",
    );
}
