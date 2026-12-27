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

const FS_HELPER: &str = "fn remove(cap: Fs) { let r: i64 = file_remove(\"x\"); if r < 0 { print_i64(r) } else { print_i64(r) } }";

#[test]
fn direct_effects_require_capability_parameters() {
    rejects(
        "fn serve() { let r: i64 = net_tcp_listen(0); if r < 0 { return } let c: i64 = net_close(r); if c < 0 { return } } fn main() { }",
        "E0430",
    );
    rejects(
        "fn remove() { let r: i64 = file_remove(\"x\"); if r < 0 { print_i64(r) } else { print_i64(r) } } fn main() { }",
        "E0430",
    );
    rejects(
        "fn list() { let entries: string = file_list(\"x\"); print(entries) } fn main() { }",
        "E0430",
    );
    rejects(
        "fn make() { let r: i64 = file_make_dir(\"x\"); if r < 0 { print_i64(r) } else { print_i64(r) } } fn main() { }",
        "E0430",
    );
    accepts(
        "fn list(cap: Fs) { let entries: string = file_list(\"x\"); print(entries) } fn main() { list(cap_fs()) }",
    );
    accepts(
        "fn make(cap: Fs) { let r: i64 = file_make_dir(\"x\"); if r < 0 { print_i64(r) } else { print_i64(r) } } fn main() { make(cap_fs()) }",
    );
    rejects(
        "var G: i64 = 0 fn read() -> i64 { return G } fn main() { }",
        "E0430",
    );
    rejects("fn f() { let c: Net = 5 } fn main() { }", "E0430");
    rejects(
        "fn f(net: Net, fs: Fs) { let wrong: Fs = net } fn main() { }",
        "E0430",
    );
    accepts("var G: i64 = 0 fn read(cap: Global) -> i64 { return G } fn main() { }");
    accepts("var G: i64 = 0 fn main() { G = 1 }");
}

#[test]
fn calls_forward_capability_requirements() {
    rejects(
        "fn remove(cap: Fs) { let r: i64 = file_remove(\"x\"); if r < 0 { print_i64(r) } else { print_i64(r) } } fn caller() { remove(cap_fs()) } fn main() { }",
        "E0430",
    );
    rejects(
        "fn outer() { inner() } fn inner() { let r: i64 = file_remove(\"x\"); if r < 0 { print_i64(r) } else { print_i64(r) } } fn main() { }",
        "E0430",
    );
    rejects(
        "fn remove(cap: Fs) { let r: i64 = file_remove(\"x\"); if r < 0 { print_i64(r) } else { print_i64(r) } } fn caller(cap: Net) { remove(cap) } fn main() { }",
        "E0430",
    );
    accepts(&format!("{FS_HELPER} fn main() {{ remove(cap_fs()) }}"));
    accepts("fn inc(cap: Global) { G += 1 } var G: i64 = 0 fn main() { inc(cap_global()) }");
}

#[test]
fn capability_constructors_are_restricted_to_roots() {
    rejects("fn f() -> Net { return cap_net() } fn main() { }", "E0431");
    rejects("fn f() -> Fs { return cap_fs() } fn main() { }", "E0431");
    rejects(
        "fn f() -> Global { return cap_global() } fn main() { }",
        "E0431",
    );
    accepts(
        "fn serve(cap: Net) { let s: i64 = net_tcp_listen(0); if s < 0 { return } let c: i64 = net_close(s); if c < 0 { return } } fn main() { serve(cap_net()) }",
    );
    accepts("fn main() { let c: Net = cap_net() }");
    rejects("fn f() -> Ffi { return cap_ffi() } fn main() { }", "E0431");
    accepts("fn main() { let c: Ffi = cap_ffi() }");
}

#[test]
fn ffi_effects_are_forbidden_even_with_capability() {
    rejects(
        "fn f() { let h: i64 = dll_open(\"x\") } fn main() { }",
        "E0450",
    );
    rejects(
        "fn f() { let s: i64 = dll_sym(1, \"x\") } fn main() { }",
        "E0450",
    );
    rejects(
        "fn f() { let r: i64 = c_call(1, 0, 0) } fn main() { }",
        "E0450",
    );
    rejects(
        "fn f(cap: Ffi) { let h: i64 = dll_open(\"x\"); if h < 0 { return } let s: i64 = dll_sym(h, \"x\"); if s < 0 { return } let r: i64 = c_call(s, 0, 0); print_i64(r) } fn main() { f(cap_ffi()) }",
        "E0450",
    );
    rejects(
        "fn main() { let h: i64 = dll_open(\"x\"); print_i64(h) }",
        "E0450",
    );
    rejects(
        "fn f(cap: Global) { let h: i64 = dll_open(\"x\"); print_i64(h) } fn main() { }",
        "E0450",
    );
}

#[test]
fn process_capability_guards_exec_capture() {
    accepts(
        "fn exec_capture(cap: Proc, program: string, args: string, timeout_ms: i64) -> string { return proc_exec_capture(cap, program, args, timeout_ms) } fn main() { let r: string = exec_capture(cap_proc(), \"cmd\", \"\", 100); print(r) }",
    );
    rejects(
        "fn launch() { let r: string = proc_exec_capture(\"cmd\", \"\", \"\", 100); print(r) } fn main() { }",
        "E0430",
    );
    rejects(
        "fn leak() -> Proc { return cap_proc() } fn main() { }",
        "E0431",
    );
    rejects(
        "fn launch(cap: Fs) { let r: string = proc_exec_capture(cap, \"cmd\", \"\", 100); print(r) } fn main() { }",
        "E0430",
    );
}
