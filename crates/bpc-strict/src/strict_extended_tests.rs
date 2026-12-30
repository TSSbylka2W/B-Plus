use crate::check_strict;
use bpc_parser::{load_program, load_program_with_tests};
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;
use std::fmt::Write as _;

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

fn hard_style_codes(source: &str) -> Vec<String> {
    let program = load_program_with_tests(source, "test.bplus").expect("parse");
    let resolution = resolve_program(&program, "test.bplus").expect("resolve");
    let checked = check_program(&program, &resolution, "test.bplus").expect("type check");
    crate::check_hard_style(&program, &resolution, &checked, "test.bplus")
        .into_iter()
        .map(|diagnostic| diagnostic.id().to_owned())
        .collect()
}

fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|code| code == expected),
        "expected {expected} for `{source}`, got {found:?}"
    );
}

#[test]
fn constant_names_must_describe_domain_role() {
    let rejected = hard_style_codes("const NUM_15: i64 = 15\nfn main() { print_i64(NUM_15) }");
    assert!(
        rejected.iter().any(|code| code == "E0540"),
        "expected E0540, got {rejected:?}"
    );
    let accepted =
        hard_style_codes("const MAX_RETRIES: i64 = 15\nfn main() { print_i64(MAX_RETRIES) }");
    assert!(
        !accepted.iter().any(|code| code == "E0540"),
        "unexpected E0540 for MAX_RETRIES: {accepted:?}"
    );
    assert!(
        hard_style_codes("fn main() { const CONST_15: i64 = 15; print_i64(CONST_15) }")
            .iter()
            .any(|code| code == "E0540")
    );
    assert!(
        hard_style_codes("fn main() { const SLOT_5: i64 = 5; print_i64(SLOT_5) }")
            .iter()
            .any(|code| code == "E0540")
    );
    assert!(
        hard_style_codes("fn main() { const MAX_RETRIES: i64 = 15; print_i64(MAX_RETRIES) }")
            .iter()
            .all(|code| code != "E0540")
    );
    assert!(
        hard_style_codes("const NUM_15: i64 = 15\nfn main() { print_i64(NUM_15) }")
            .iter()
            .any(|code| code == "E0540")
    );
}

#[test]
fn exhaustiveness_reports_e0510_for_bool_enum_and_ranges() {
    rejects(
        "enum Color { Red, Green, Blue } fn f(c: Color) -> i64 { match c { Color.Red => { return 1 } Color.Green => { return 2 } } }",
        "E0510",
    );
    rejects(
        "fn f(b: bool) -> i64 { match b { true => { return 1 } } }",
        "E0510",
    );
    rejects(
        "fn f(x: i64[0..3]) -> i64 { match x { 0 => { return 0 } 1 => { return 1 } } }",
        "E0510",
    );
    rejects(
        "fn f(b: bool) -> i64 { match b { true => { return 1 } true => { return 2 } } }",
        "E0510",
    );
    accepts(
        "enum Color { Red, Green } fn f(c: Color) -> i64 { match c { Color.Red => { return 1 } Color.Green => { return 2 } } }",
    );
    accepts("fn f(b: bool) -> i64 { match b { true => { return 1 } false => { return 2 } } }");
    accepts("fn f(x: i64) -> i64 { match x { 0 => { return 0 } _ => { return 1 } } }");
}

#[test]
fn total_loops_infer_decreases_and_check_progress() {
    accepts(
        "#[total] fn count(n: i64) -> i64 { var i: i64 = n; while i > 0 { i -= 1 } return i } fn main() { }",
    );
    accepts(
        "#[total] fn up(n: i64) -> i64 { var i: i64 = 0; while i < n { i += 1 } return i } fn main() { }",
    );
    accepts(
        "#[total] fn count(n: i64) -> i64 decreases(i) { var i: i64 = n; while i > 0 { i -= 1 } return i } fn main() { }",
    );
    rejects(
        "#[total] fn count(n: i64) -> i64 decreases(i) { var i: i64 = n; while i > 0 { i += 1 } return i } fn main() { }",
        "E0511",
    );
    rejects(
        "#[total] fn bad(n: i64) -> i64 { var i: i64 = 0; while i < n { i -= 1 } return i } fn main() { }",
        "E0511",
    );
}

#[test]
fn total_recursion_with_decreases_is_accepted() {
    accepts(
        "#[total] fn countdown(n: i64[0..100]) -> i64[0..100] decreases(n) { if n > 0 { return countdown(n - 1) } return 0 } fn main() { }",
    );
    rejects(
        "#[total] fn bad(n: i64[0..100]) -> i64[0..100] decreases(n) { if n > 0 { return bad(n) } return 0 } fn main() { }",
        "E0511",
    );
    rejects(
        "fn rec(n: i64) -> i64 { if n <= 0 { return 0 } return rec(n - 1) } fn main() { }",
        "E0425",
    );
}

#[test]
fn contracts_report_e0512_at_call_sites_and_returns() {
    rejects(
        "fn need(x: i64) requires(x > 0) { } fn main() { need(0) }",
        "E0512",
    );
    rejects(
        "fn need(x: i64) requires(x > 0) { } fn main() { var x: i64 = 0; need(x) }",
        "E0512",
    );
    accepts(
        "fn need(x: i64) requires(x > 0) { } fn main() { var x: i64 = 0; if x > 0 { need(x) } }",
    );
    accepts("fn need(x: i64[1..10]) requires(x > 0) { } fn main() { need(5) }");
    rejects(
        "fn f(x: i64) -> i64 ensures(result >= 0) { return x } fn main() { }",
        "E0512",
    );
    accepts(
        "fn f(x: i64) -> i64 ensures(result >= 0) { if x >= 0 { return x } return 0 } fn main() { }",
    );
    accepts("fn f(x: i64) -> i64 ensures(result <= 10) { return 3 } fn main() { }");
}

#[test]
fn contracts_evaluate_bitwise_shift_and_arithmetic_intervals() {
    accepts("fn need(flags: i64) requires((flags & 255) < 256) { } fn main() { need(13) }");
    rejects(
        "fn need(flags: i64) requires((flags & 127) < 64) { } fn probe(flags: i64) { need(flags) } fn main() { }",
        "E0512",
    );
    accepts(
        "fn need(x: u64[0..64]) requires((x >> 3) < 8) { } fn probe(x: u64[0..64]) { need(x) } fn main() { }",
    );
    rejects(
        "fn need(x: u64[0..64]) requires((x >> 2) < 8) { } fn probe(x: u64[0..64]) { need(x) } fn main() { }",
        "E0512",
    );
    accepts(
        "fn need(row: i64[0..4], col: i64[0..8]) requires(row * 8 + col < 32) { } fn probe(row: i64[0..4], col: i64[0..8]) { need(row, col) } fn main() { }",
    );
    rejects(
        "fn need(row: i64[0..4], col: i64[0..8]) requires(row * 8 + col < 24) { } fn probe(row: i64[0..4], col: i64[0..8]) { need(row, col) } fn main() { }",
        "E0512",
    );
}

#[test]
fn pure_and_effect_attributes_report_e0513() {
    rejects("pure fn f() { print_i64(1) } fn main() { }", "E0513");
    rejects(
        "fn helper() { print_i64(1) } pure fn f() { helper() } fn main() { }",
        "E0513",
    );
    rejects("#[no_io] fn f() { print_i64(1) } fn main() { }", "E0513");
    rejects(
        "#[no_alloc] fn f() { let p: i64 = mem_alloc(8); if p == 0 { return } mem_free(p) } fn main() { }",
        "E0513",
    );
    accepts(
        "pure fn add(a: i64, b: i64) -> i64 { return a + b } fn main() { print_i64(add(1, 2)) }",
    );
}

#[test]
fn tainted_network_paths_cannot_reach_directory_builtins() {
    let source = "fn main() { let fd: i64 = net_tcp_listen(0); if fd < 0 { return } let buf: i64 = mem_alloc(16); if buf == 0 { return } let n: i64 = net_recv(fd, buf, 8); if n <= 0 { mem_free(buf); return } let entries: string = file_list(buf as string); print(entries); let made: i64 = file_make_dir(buf as string); if made < 0 { print_i64(made) } mem_free(buf); let c: i64 = net_close(fd); if c < 0 { print_i64(c) } }";
    rejects(source, "E0460");
}

#[test]
fn must_use_ignored_values_report_e0514() {
    rejects(
        "#[must_use] fn f() -> i64 { return 1 } fn main() { f() }",
        "E0514",
    );
    rejects("fn main() { file_list(\"x\") }", "E0514");
    rejects("fn main() { file_make_dir(\"x\") }", "E0514");
    accepts("#[must_use] fn f() -> i64 { return 1 } fn main() { let x: i64 = f(); print_i64(x) }");
    accepts("fn main() { let entries: string = file_list(\"x\"); print(entries) }");
    accepts(
        "fn main() { let r: i64 = file_make_dir(\"x\"); if r < 0 { print_i64(r) } else { print_i64(r) } }",
    );
    rejects(
        "fn g() -> Option<i64> { return Option::<i64>.Some(1) } fn main() { g() }",
        "E0514",
    );
    accepts(
        "fn g() -> Option<i64> { return Option::<i64>.Some(1) } fn main() { let x: Option<i64> = g(); print_i64(0) }",
    );
}

#[test]
fn forbid_unsafe_reports_e0515() {
    rejects(
        "#![forbid(unsafe)] fn f(p: *i64) { } fn main() { }",
        "E0515",
    );
    rejects(
        "#![forbid(unsafe_code)] fn f(p: *i64) { } fn main() { }",
        "E0515",
    );
    rejects(
        "#![forbid(unsafe)] fn main() { let unsafe: i64 = 1; print_i64(unsafe) }",
        "E0515",
    );
    accepts(
        "#![forbid(unsafe)] fn f(x: i64) -> i64 { return x + 1 } fn main() { print_i64(f(1)) }",
    );
    accepts("fn f(p: *i64) { } fn main() { }");
}

#[test]
fn pipeline_passes_default_to_no_alloc_e0513() {
    rejects(
        "pipeline P { resource out { type = output format = \"rgba8\" } pass apply { let p: i64 = mem_alloc(8) } } fn main() { }",
        "E0513",
    );
    accepts(
        "pipeline P { resource out { type = output format = \"rgba8\" } pass apply { dispatch(8, 8, 1) } } fn main() { }",
    );
}

fn hard_style_has(source: &str, code: &str) -> bool {
    let found = hard_style_codes(source);
    found.iter().any(|candidate| candidate == code)
}
mod strict_extended_tests_part1;
