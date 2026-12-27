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
fn bounds_requires_proof_and_accepts_guards() {
    rejects(
        "fn main() { var xs: [3]i64 = [1, 2, 3]; var i: i64 = 3; print_i64(xs[i]) }",
        "E0411",
    );
    rejects(
        "fn main() { var xs: [3]i64 = [1, 2, 3]; var i: i64 = 0; print_i64(xs[i - 1]) }",
        "E0411",
    );
    accepts(
        "fn main() { var xs: [3]i64 = [1, 2, 3]; var i: i64 = 0; while i < 3 { print_i64(xs[i]); i += 1 } }",
    );
    accepts(
        "fn sum(xs: []i64) -> i64 { var t: i64 = 0; var i: i64 = 0; while i < len(xs) { t += xs[i]; i += 1 } return t } fn main() { }",
    );
    accepts("fn main() { var xs: [3]i64 = [1, 2, 3]; var i: i64 = 0; if i < 2 { xs[i + 1] = 4 } }");
}

#[test]
fn safe_math_rejects_zero_divisors_and_overflow() {
    rejects(
        "fn divide(a: i64, b: i64) -> i64 { return a / b } fn main() { }",
        "E0412",
    );
    rejects(
        "fn remain(a: i64, b: i64) -> i64 { return a % b } fn main() { }",
        "E0412",
    );
    rejects(
        "fn f(x: i64) { let p: i64 = mem_alloc(x + 1); if p == 0 { return } mem_free(p) } fn main() { }",
        "E0412",
    );
    accepts(
        "fn divide(a: i64, b: i64) -> i64 { if b != 0 { return a / b } return 0 } fn main() { }",
    );
    accepts(
        "fn f(x: i64) { if x < 100 { let p: i64 = mem_alloc(x + 1); if p == 0 { return } mem_free(p) } } fn main() { }",
    );
}

#[test]
fn linear_resources_require_release_on_every_path() {
    rejects(
        "fn main() { let fd: i64 = file_open(\"x\", 0); if fd < 0 { return } }",
        "E0413",
    );
    rejects(
        "fn main() { let fd: i64 = file_open(\"x\", 0); if fd < 0 { return } let a: i64 = file_close(fd); if a < 0 { return } let b: i64 = file_close(fd); if b < 0 { return } }",
        "E0413",
    );
    rejects(
        "fn main() { let fd: i64 = file_open(\"x\", 0); if fd < 0 { return } if 1 < 2 { let a: i64 = file_close(fd); if a < 0 { return } } }",
        "E0413",
    );
    rejects(
        "fn work() -> i64 { return 0 } fn main() { let t: i64 = thread_spawn(work, 0) }",
        "E0420",
    );
    accepts(
        "fn main() { let fd: i64 = file_open(\"x\", 0); if fd < 0 { return } if 1 < 2 { let a: i64 = file_close(fd); if a < 0 { return } } else { let b: i64 = file_close(fd); if b < 0 { return } } }",
    );
    accepts(
        "fn open(cap: Fs) -> i64 { let fd: i64 = file_open(\"x\", 0); if fd < 0 { return -1 } return fd } fn main() { }",
    );
}

#[test]
fn definite_init_requires_writes_on_all_paths() {
    rejects("fn main() { var x: i64; print_i64(x) }", "E0414");
    rejects(
        "fn main() { var x: i64; if 1 < 2 { x = 1 } print_i64(x) }",
        "E0414",
    );
    rejects(
        "fn main() { var xs: [3]i64; xs[0] = 1; print_i64(xs[1]) }",
        "E0414",
    );
    rejects(
        "struct P { x: i64 y: i64 } fn main() { var p: P; p.x = 1; print_i64(p.y) }",
        "E0414",
    );
    rejects(
        "fn main() { var xs: [16]u8 var i: i64 = 0 while i < 8 { xs[i] = 1 i += 1 } let v: u8x16 = xs as u8x16 print_i64(sizeof(v)) }",
        "E0414",
    );
    accepts(
        "fn main() { var xs: [16]u8 var i: i64 = 0 while i < 16 { xs[i] = 1 i += 1 } let v: u8x16 = xs as u8x16 print_i64(sizeof(v)) }",
    );
    accepts("fn main() { var x: i64; if 1 < 2 { x = 1 } else { x = 2 } print_i64(x) }");
    accepts(
        "fn main() { var xs: [3]i64; var i: i64 = 0; while i < 3 { xs[i] = 1; i += 1 } print_i64(xs[2]) }",
    );
    accepts(
        "struct P { x: i64 y: i64 } fn main() { var p: P; p.x = 1; p.y = 2; print_i64(p.x + p.y) }",
    );
}

#[test]
fn thread_isolation_rejects_shared_global_writes() {
    rejects(
        "var SHARED: i64 = 0 fn work() -> i64 { SHARED = 1 return 0 } fn main() { let t: i64 = thread_spawn(work, 0); thread_join(t) }",
        "E0415",
    );
    rejects(
        "var SHARED: i64 = 0 fn helper() -> i64 { SHARED = 1 return 0 } fn work() -> i64 { return helper() } fn main() { let t: i64 = thread_spawn(work, 0); thread_join(t) }",
        "E0415",
    );
    accepts(
        "var SHARED: i64 = 0 fn work() -> i64 { return 0 } fn bump(cap: Global) { atomic_add(SHARED, 1) } fn main() { let t: i64 = thread_spawn(work, 0); thread_join(t); bump(cap_global()) }",
    );
    accepts("var SHARED: i64 = 0 fn main() { SHARED = 1 }");
}

#[test]
fn must_check_rejects_ignored_statuses_and_scopes_resources() {
    rejects("fn main() { write_file(\"x\", \"y\") }", "E0416");
    rejects("fn main() { print_i64(file_remove(\"x\")) }", "E0416");
    rejects(
        "fn main() { let p: i64 = mem_alloc(8); mem_free(p) }",
        "E0416",
    );
    rejects("fn main() { let r: i64 = file_remove(\"x\") }", "E0416");
    rejects("fn main() { let r: i64 = file_make_dir(\"x\") }", "E0416");
    rejects("fn main() { print_i64(file_make_dir(\"x\")) }", "E0416");
    accepts(
        "fn main() { let r: i64 = file_remove(\"x\"); if r < 0 { print_i64(r) } else { print_i64(r) } }",
    );
    accepts(
        "fn main() { let r: i64 = file_make_dir(\"x\"); if r < 0 { print_i64(r) } else { print_i64(r) } }",
    );
    accepts("fn main() { let entries: string = file_list(\"x\"); print(entries) }");
    accepts("fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } mem_free(p) }");
}

fn typecheck_rejects(source: &str, expected: &str) {
    let program = match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    };
    let resolution = match resolve_program(&program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let codes: Vec<String> = match check_program(&program, &resolution, "test.bplus") {
        Ok(_) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    };
    assert!(
        codes.iter().any(|code| code == expected),
        "expected {expected}, got {codes:?}"
    );
}

#[test]
fn ownership_rejects_ref_fields_globals_and_local_returns() {
    rejects("struct Holder { r: &i64 } fn main() { }", "E0417");
    typecheck_rejects(
        "fn bad() -> &i64 { var x: i64 = 1; return &x } fn main() { }",
        "E0334",
    );
    rejects(
        "var GLOBAL: i64 = 1 var STORED: &i64 = &GLOBAL fn main() { }",
        "E0417",
    );
    accepts(
        "fn read(p: &i64) -> i64 { return *p } fn pass(p: &i64) -> &i64 { return p } fn main() { var x: i64 = 1; let r: &i64 = &x; print_i64(read(pass(r))) }",
    );
}
