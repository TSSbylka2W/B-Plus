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
fn discarded_fresh_resources_are_rejected() {
    rejects("fn main() { file_open(\"x\", 0) }", "E0429");
    rejects("fn main() { mem_alloc(8) }", "E0429");
    rejects("fn main() { mem_alloc_zeroed(8) }", "E0429");
    rejects("var G: i64 = mem_alloc(8) fn main() { }", "E0429");
}

#[test]
fn resources_cannot_be_stored_in_aggregates_or_fields() {
    rejects("fn main() { let xs: [1]i64 = [mem_alloc(8)] }", "E0429");
    rejects(
        "struct S { fd: i64 } fn main() { let s: S = S { fd: file_open(\"x\", 0) } }",
        "E0429",
    );
    rejects(
        "struct S { fd: i64 } fn main() { var s: S = S { fd: -1 }; s.fd = file_open(\"x\", 0) }",
        "E0429",
    );
    rejects(
        "fn main() { var xs: [1]i64 = [0]; let p: i64 = mem_alloc(8); if p == 0 { return } xs[0] = p }",
        "E0429",
    );
}

#[test]
fn resources_cannot_be_passed_to_borrowing_parameters() {
    rejects(
        "fn sink(x: i64) { print_i64(x) } fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } sink(p) }",
        "E0429",
    );
}

#[test]
fn closing_helpers_and_passthrough_are_accepted() {
    accepts(
        "fn main() { let fd: i64 = file_open(\"x\", 0); if fd < 0 { return } let c: i64 = file_close(fd); if c < 0 { return } }",
    );
    accepts(
        "fn open(cap: Fs) -> i64 { let fd: i64 = file_open(\"x\", 0); if fd < 0 { return -1 } return fd } fn main() { }",
    );
    accepts(
        "fn release(p: i64) { mem_free(p) } fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } release(p) }",
    );
    accepts(
        "fn pass(p: i64) -> i64 { return p } fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } let q: i64 = pass(p); mem_free(q) }",
    );
    accepts("fn identity(x: i64) -> i64 { return x } fn main() { print_i64(identity(42)) }");
}

#[test]
fn leaked_returned_resources_are_rejected() {
    rejects(
        "fn open(cap: Fs) -> i64 { let fd: i64 = file_open(\"x\", 0); if fd < 0 { return -1 } return fd } fn main() { open(cap_fs()) }",
        "E0429",
    );
}

#[test]
fn array_repeat_rejects_resources_and_accepts_copyable_values() {
    rejects(
        "fn main() { let xs: [2]i64 = [mem_alloc(8); 2]; print_i64(xs[0]) }",
        "E0429",
    );
    rejects(
        "fn main() { let xs: [4]i64 = [file_open(\"x\", 0); 4]; print_i64(xs[0]) }",
        "E0429",
    );
    accepts("fn main() { var xs: [1024]i64 = [0; 1024]; print_i64(xs[0]) }");
    accepts("fn main() { var xs: [8]string = [\"\"; 8]; print(xs[0]) }");
}
