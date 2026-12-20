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
    assert!(
        found.is_empty(),
        "expected clean check for `{source}`, got {found:?}"
    );
}

fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|code| code == expected),
        "expected {expected} for `{source}`, got {found:?}"
    );
}

#[test]
fn bitmask_limits_index_range() {
    accepts("fn at(buf: [8]i64, flags: i64) -> i64 { return buf[flags & 7] } fn main() { }");
    rejects(
        "fn at(buf: [8]i64, flags: i64) -> i64 { return buf[flags & 15] } fn main() { }",
        "E0411",
    );
    accepts("fn main() { let flags: i64 = 13; let x: i64[0..8] = flags & 7; print_i64(x) }");
}

#[test]
fn bitmask_guard_refines_covered_bounded_variable() {
    accepts(
        "fn pick(buf: [8]i64, x: i64[0..64]) -> i64 { if (x & 63) < 8 { return buf[x] } return 0 } fn main() { }",
    );
    rejects(
        "fn pick(buf: [8]i64, x: i64[0..64]) -> i64 { if (x & 31) < 8 { return buf[x] } return 0 } fn main() { }",
        "E0411",
    );
}

#[test]
fn bitwise_or_xor_shift_bounds() {
    accepts(
        "fn mixed(flags: i64) -> i64[16..32] { let low: i64 = flags & 15; let value: i64 = low | 16; return value } fn main() { }",
    );
    accepts(
        "fn xor(flags: i64) -> i64[0..16] { let low: i64 = flags & 15; let value: i64 = low ^ 12; return value } fn main() { }",
    );
    accepts(
        "fn shifted(flags: i64) -> i64[1..9] { let shift: i64 = flags & 3; let value: i64 = 1 << shift; return value } fn main() { }",
    );
    accepts(
        "fn shifted(flags: i64) -> i64[0..16] { let shift: i64 = flags & 1; let value: i64 = 15 >> shift; return value } fn main() { }",
    );
    rejects(
        "fn mixed(flags: i64) -> i64[0..8] { let low: i64 = flags & 15; let value: i64 = low | 16; return value } fn main() { }",
        "E0445",
    );
}

#[test]
fn constant_mask_and_unsigned_right_shift_interval_rules() {
    accepts(
        "fn at(buf: [8]i64, flags: i64) -> i64 { let mask: i64 = 7; return buf[flags & mask] } fn main() { }",
    );
    accepts("fn at(buf: [8]i64, x: i64[0..64]) -> i64 { return buf[x >> 3] } fn main() { }");
    rejects(
        "fn at(buf: [8]i64, x: i64[0..64]) -> i64 { return buf[x >> 2] } fn main() { }",
        "E0411",
    );
}

#[test]
fn two_dimensional_index_uses_arithmetic_intervals() {
    accepts(
        "fn grid(buf: [32]i64, row: i64[0..4], col: i64[0..8]) -> i64 { return buf[row * 8 + col] } fn main() { }",
    );
    rejects(
        "fn grid(buf: [24]i64, row: i64[0..4], col: i64[0..8]) -> i64 { return buf[row * 8 + col] } fn main() { }",
        "E0411",
    );
    accepts(
        "fn grid(buf: [24]i64, row: i64, col: i64) -> i64 { if row >= 0 && row < 3 && col >= 0 && col < 8 { return buf[row * 8 + col] } return 0 } fn main() { }",
    );
}
