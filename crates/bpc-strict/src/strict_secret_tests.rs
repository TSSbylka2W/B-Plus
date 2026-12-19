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
fn secret_wipe_accepts_matching_constant_length() {
    accepts("fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } mem_free_secret(p, 8) }");
    accepts(
        "fn main() { let p: i64 = mem_alloc_zeroed(16); if p == 0 { return } let r: i64 = mem_free_secret(p, 16); if r < 0 { print_i64(r) } }",
    );
    accepts(
        "fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } let q: i64 = p; mem_free_secret(q, 8) }",
    );
}

#[test]
fn secret_wipe_requires_exact_allocation_length() {
    rejects(
        "fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } mem_free_secret(p, 4) }",
        "E0421",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } mem_free_secret(p, 16) }",
        "E0421",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } mem_free_secret(p, 8 + 1) }",
        "E0421",
    );
    rejects(
        "fn wipe_len(n: i64) { let p: i64 = mem_alloc(8); if p == 0 { return } mem_free_secret(p, n) } fn main() { }",
        "E0421",
    );
}

#[test]
fn secret_wipe_requires_tracked_constant_allocation() {
    rejects(
        "fn wipe(p: i64) { mem_free_secret(p, 8) } fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } wipe(p) }",
        "E0421",
    );
    rejects(
        "fn f(n: i64) { if n > 0 && n < 16 { let p: i64 = mem_alloc(n); if p == 0 { return } mem_free_secret(p, n) } } fn main() { }",
        "E0421",
    );
}

#[test]
fn secret_wipe_respects_resource_and_in_flight_rules() {
    rejects(
        "fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } mem_free_secret(p, 8); mem_free_secret(p, 8) }",
        "E0413",
    );
    rejects(
        "fn sink(p: i64) { print_i64(p) } fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } sink(p) }",
        "E0429",
    );
    rejects(
        "fn main() { let ring: i64 = io_uring_create(64); if ring < 0 { return } let buf: i64 = mem_alloc(64); if buf == 0 { let c: i64 = io_uring_close(ring); if c < 0 { print_i64(c) } return } let started: i64 = io_uring_recv(ring, 3, buf, 32); if started < 0 { print_i64(started) } mem_free_secret(buf, 64); let c: i64 = io_uring_close(ring); if c < 0 { print_i64(c) } }",
        "E0423",
    );
}

#[test]
fn secret_marker_accepts_constant_compare_and_wipe() {
    accepts(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let q: i64 = mem_alloc(16); if q == 0 { mem_free_secret(p, 16); return } mem_mark_secret(q); let eq: bool = mem_const_eq(p, q, 16); if eq { print_i64(1) } mem_free_secret(p, 16); mem_free_secret(q, 16) }",
    );
    accepts(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let q: i64 = p; let same: bool = mem_const_eq(q, q, 16); mem_free_secret(q, 16) }",
    );
}

#[test]
fn secret_marker_rejects_plain_free() {
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); mem_free(p) }",
        "E0432",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let q: i64 = p; mem_free(q) }",
        "E0432",
    );
}

#[test]
fn secret_data_cannot_be_printed() {
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); print(p as string); mem_free_secret(p, 16) }",
        "E0433",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let b: i64 = mem_read_u8(p, 0); print_i64(b); mem_free_secret(p, 16) }",
        "E0433",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let s: string = i64_to_string(mem_read_u8(p, 0)); print(s); mem_free_secret(p, 16) }",
        "E0433",
    );
}

#[test]
fn secret_data_cannot_be_compared_or_branched_normally() {
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let b: i64 = mem_read_u8(p, 0); if b == 65 { print_i64(1) } mem_free_secret(p, 16) }",
        "E0434",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); if mem_read_u8(p, 0) == 65 { print_i64(1) } mem_free_secret(p, 16) }",
        "E0434",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let b: i64 = mem_read_i64(p, 0); match b { 0 => print_i64(1), _ => print_i64(2) } mem_free_secret(p, 16) }",
        "E0434",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let c: i64 = strcmp(p as string, \"abc\"); if c == 0 { print_i64(1) } mem_free_secret(p, 16) }",
        "E0434",
    );
}

#[test]
fn secret_marker_propagates_through_copy() {
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let q: i64 = mem_alloc(16); if q == 0 { mem_free(p); return } mem_mark_secret(p); let copied: i64 = mem_copy(q, p, 16); let b: i64 = mem_read_u8(q, 0); if b == 65 { print_i64(1) } mem_free_secret(p, 16); mem_free_secret(q, 16) }",
        "E0434",
    );
}
