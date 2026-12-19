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
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|code| code == expected),
        "expected {expected}, got {found:?}"
    );
}

const OPTION_PROGRAM: &str =
    "fn main() { let o: Option<i64> = Option::<i64>.Some(3) print_i64(0) }";
const RESULT_PROGRAM: &str =
    "fn main() { let r: Result<i64, i64> = Result::<i64, i64>.Ok(3) print_i64(0) }";

#[test]
fn unwrap_style_calls_are_rejected() {
    rejects(
        "fn main() { let o: Option<i64> = Option::<i64>.Some(3) print_i64(o.unwrap()) }",
        "E0436",
    );
    rejects(
        "fn main() { let o: Option<i64> = Option::<i64>.Some(3) print_i64(o.unwrap_unchecked()) }",
        "E0436",
    );
    rejects(
        "fn main() { let r: Result<i64, i64> = Result::<i64, i64>.Err(1) print_i64(r.expect(\"x\")) }",
        "E0436",
    );
    rejects(
        "fn main() { let r: Result<i64, i64> = Result::<i64, i64>.Ok(3) print_i64(r.expect(\"ok\")) }",
        "E0436",
    );
    accepts(OPTION_PROGRAM);
    accepts(RESULT_PROGRAM);
}

#[test]
fn critical_enum_catch_all_is_rejected() {
    rejects(
        "fn f(o: Option<i64>) { match o { _ => { print_i64(0) } } } fn main() { }",
        "E0437",
    );
    rejects(
        "fn f(r: Result<i64, i64>) { match r { _ => { print_i64(0) } } } fn main() { }",
        "E0437",
    );
    rejects(
        "enum Status { Ok(i64), Fail(i64) } fn f(s: Status) { match s { _ => { print_i64(0) } } } fn main() { }",
        "E0437",
    );
    rejects(
        "enum Error { Bad, Worse } fn f(e: Error) { match e { _ => { print_i64(0) } } } fn main() { }",
        "E0437",
    );
    rejects(
        "#[critical] enum Mode { Fast, Safe } fn f(m: Mode) { match m { x => { print_i64(0) } } } fn main() { }",
        "E0437",
    );
    rejects(
        "fn f(o: Option<i64>) { match o { Option::<i64>.Some(v) => { print_i64(v) } _ => { print_i64(0) } } } fn main() { }",
        "E0437",
    );
}

#[test]
fn critical_enum_explicit_matches_are_accepted() {
    accepts(
        "enum Status { Ok(i64), Fail(i64), Pending } fn f(s: Status) { match s { Status.Ok(v) => { print_i64(v) } Status.Fail(c) => { print_i64(c) } Status.Pending => { print_i64(0) } } } fn main() { }",
    );
    accepts(
        "fn f(o: Option<i64>) { match o { Option::<i64>.Some(v) => { print_i64(v) } Option::<i64>.None => { print_i64(0) } } } fn main() { }",
    );
    accepts(
        "fn f(r: Result<i64, i64>) { match r { Result::<i64, i64>.Ok(v) => { print_i64(v) } Result::<i64, i64>.Err(e) => { print_i64(e) } } } fn main() { }",
    );
    accepts(
        "#[critical] enum Mode { Fast, Safe } fn f(m: Mode) { match m { Mode.Fast => { print_i64(1) } Mode.Safe => { print_i64(2) } } } fn main() { }",
    );
}

#[test]
fn noncritical_enum_catch_all_stays_allowed() {
    accepts(
        "enum Color { Red, Green } fn f(c: Color) { match c { Color.Red => { print_i64(1) } _ => { print_i64(0) } } } fn main() { }",
    );
}
