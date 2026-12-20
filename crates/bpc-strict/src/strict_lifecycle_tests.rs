use crate::check_strict;
use bpc_parser::{load_program, parse_program};
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn evaluate(program: &bpc_parser::ast::Program) -> Vec<String> {
    let resolution = match resolve_program(program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(program, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("type check failed: {:?}", error.diagnostics()),
    };
    match check_strict(program, &resolution, &checked, "test.bplus") {
        Ok(()) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| format!("{}: {}", diagnostic.id(), diagnostic.message()))
            .collect(),
    }
}

fn codes(source: &str) -> Vec<String> {
    match parse_program(source, "test.bplus") {
        Ok(program) => evaluate(&program),
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}

fn loaded_codes(source: &str) -> Vec<String> {
    match load_program(source, "test.bplus") {
        Ok(program) => evaluate(&program),
        Err(error) => panic!("load failed: {error:?}"),
    }
}

fn accepts(source: &str) {
    let found = codes(source);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|line| line.starts_with(expected)),
        "expected {expected}, got {found:?}"
    );
}

const LISTEN: &str = "var listener: i64 = net_tcp_listen(0); if listener < 0 { print_i64(listener) } let set: i64 = net_set_timeout(listener, 5000); if set < 0 { print_i64(set) } var s: i64 = net_tcp_accept(listener); if s < 0 { print_i64(s) } let sset: i64 = net_set_timeout(s, 5000); if sset < 0 { print_i64(sset) }";

fn socket_program(body: &str) -> String {
    format!(
        "var M: i64 = 0 fn main() {{ {LISTEN} {body} let c: i64 = net_close(s); if c < 0 {{ print_i64(c) }} let d: i64 = net_close(listener); if d < 0 {{ print_i64(d) }} }}"
    )
}

#[test]
fn nested_scopes_release_resources_on_every_path() {
    let nested = "fn main() { let fd: i64 = file_open(\"x\", 0); if fd < 0 { return } \
         if 1 < 2 { let p: i64 = mem_alloc(8); if p == 0 { return } } \
         else { print_i64(fd) } }";
    let found = loaded_codes(nested);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
    accepts(
        "fn main() { let fd: i64 = { let x: i64 = file_open(\"x\", 0); \
         if x < 0 { return } x }; \
         let c: i64 = file_close(fd); if c < 0 { return } }",
    );
    let block_returned = "fn main() { let fd: i64 = { let x: i64 = file_open(\"x\", 0); \
         if x < 0 { return } x }; if fd < 0 { return } \
         let c: i64 = file_close(fd); if c < 0 { return } }";
    let found = loaded_codes(block_returned);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
    let nested_return = "fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } \
         if 1 < 2 { return } mem_free(p) }";
    rejects(nested_return, "E0413");
    let dropped_return = "fn main() { let p: i64 = mem_alloc(8); \
         if p == 0 { return } if 1 < 2 { return } }";
    let found = loaded_codes(dropped_return);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
    rejects(
        "fn main() { if 1 < 2 { let p: i64 = mem_alloc(8); if p == 0 { return } } }",
        "E0413",
    );
    rejects(
        "fn f(flag: bool) { let p: i64 = mem_alloc(8); if p == 0 { return } \
         if flag { return } mem_free(p) } fn main() { }",
        "E0413",
    );
    accepts(
        "fn f(flag: bool) { let p: i64 = mem_alloc(8); if p == 0 { return } \
         if flag { mem_free(p); return } mem_free(p) } fn main() { }",
    );
}

#[test]
fn early_loop_exits_check_inner_scopes() {
    rejects(
        "fn main() { loop { let p: i64 = mem_alloc(8); if p == 0 { return } \
         if 1 < 2 { break } mem_free(p) } }",
        "E0413",
    );
    rejects(
        "fn main() { var i: i64 = 0; while i < 10 { let p: i64 = mem_alloc(8); \
         if p == 0 { return } i += 1; if i == 2 { continue } mem_free(p) } }",
        "E0413",
    );
    rejects(
        "fn main() { var i: i64 = 0; loop { let p: i64 = mem_alloc(8); \
         if p == 0 { return } i += 1; if i == 2 { break } mem_free(p) } }",
        "E0413",
    );
    accepts(
        "fn main() { let p: i64 = mem_alloc(8); if p == 0 { return } var i: i64 = 0; \
         while i < 2 { var x: i64 = 0; while x < 2 { \
         if x == 1 { break } x += 1 } if i == 1 { break } i += 1 } mem_free(p) }",
    );
    accepts(
        "fn main() { loop { if 1 < 2 { let p: i64 = mem_alloc(8); \
         if p == 0 { return } mem_free(p) break } } }",
    );
}

#[test]
fn locks_are_tracked_per_mutex_and_scope() {
    rejects("var M: i64 = 0 fn main() { mutex_lock(M) }", "E0413");
    rejects(
        "var M: i64 = 0 fn main() { if 1 < 2 { mutex_lock(M) } }",
        "E0413",
    );
    rejects(
        "var M: i64 = 0 fn main() { mutex_lock(M); if 1 < 2 { mutex_unlock(M) } }",
        "E0413",
    );
    rejects(
        "var M: i64 = 0 fn main() { mutex_lock(M); if 1 < 2 { return } mutex_unlock(M) }",
        "E0413",
    );
    rejects(
        "var M: i64 = 0 fn main() { loop { mutex_lock(M) break } }",
        "E0413",
    );
    rejects(
        "var A: i64 = 0 var B: i64 = 0 fn main() { mutex_lock(A); mutex_unlock(B) }",
        "E0413",
    );
    accepts(
        "var M: i64 = 0 fn main() { mutex_lock(M); if 1 < 2 { mutex_unlock(M) } \
         else { mutex_unlock(M) } }",
    );
    accepts(
        "var A: i64 = 0 var B: i64 = 0 fn main() { mutex_lock(A); mutex_lock(B); \
         mutex_unlock(A); mutex_unlock(B) }",
    );
}

#[test]
fn repeated_mutex_lock_is_rejected() {
    rejects(
        "var M: i64 = 0 fn main() { mutex_lock(M); mutex_lock(M); \
         mutex_unlock(M); mutex_unlock(M) }",
        "E0451",
    );
    rejects(
        "var M: i64 = 0 fn main() { mutex_lock(M); if 1 < 2 { mutex_lock(M); \
         mutex_unlock(M) } mutex_unlock(M) }",
        "E0451",
    );
    accepts(
        "var M: i64 = 0 fn main() { mutex_lock(M); mutex_unlock(M); \
         mutex_lock(M); mutex_unlock(M) }",
    );
    accepts(
        "var A: i64 = 0 var B: i64 = 0 fn main() { mutex_lock(A); mutex_lock(B); \
         mutex_unlock(B); mutex_unlock(A) }",
    );
}

#[test]
fn wrong_mutex_unlock_keeps_other_lock_held() {
    let source = socket_program(
        "mutex_lock(M); var other: i64 = 0; mutex_unlock(other); \
         let r: i64 = net_recv(s, 0, 4); if r < 0 { print_i64(r) }",
    );
    rejects(&source, "E0418");
}

#[test]
fn optional_scopes_exit_checks() {
    rejects(
        "fn main() { if 1 < 2 { let r: i64 = file_remove(\"x\") } }",
        "E0416",
    );
    rejects(
        "fn work() -> i64 { return 0 } fn main() { \
         if 1 < 2 { let t: i64 = thread_spawn(work, 0) } }",
        "E0420",
    );
    let send = socket_program("{ let r: i64 = net_send(s, 0, 4); if r < 0 { print_i64(r) } }");
    rejects(&send, "E0419");
    let inflight = "fn main() { let ring: i64 = io_uring_create(64); if ring < 0 { return } \
         { let buf: i64 = mem_alloc(64); if buf == 0 { return } \
         let r: i64 = io_uring_recv(ring, 3, buf, 32); if r < 0 { print_i64(r) } } \
         let c: i64 = io_uring_close(ring); if c < 0 { print_i64(c) } }";
    rejects(inflight, "E0423");
    let break_inflight = "fn main() { let ring: i64 = io_uring_create(64); \
         if ring < 0 { return } loop { let buf: i64 = mem_alloc(64); \
         if buf == 0 { return } let r: i64 = io_uring_recv(ring, 3, buf, 32); \
         if r < 0 { print_i64(r) } break } \
         let c: i64 = io_uring_close(ring); if c < 0 { print_i64(c) } }";
    rejects(break_inflight, "E0423");
}

#[test]
fn match_arms_have_their_own_scope() {
    accepts(
        "fn main() { let x: i64 = 1; match x { \
         0 => { let p: i64 = mem_alloc(8); if p == 0 { return } \
         let f: i64 = mem_free(p); if f < 0 { print_i64(f) } }, \
         _ => { print_i64(x) }, } }",
    );
    rejects(
        "fn main() { let x: i64 = 1; match x { \
         0 => { print_i64(0) }, \
         _ => { let p: i64 = mem_alloc(8); if p == 0 { return } }, } }",
        "E0413",
    );
}

#[test]
fn task_scope_exit_clears_spawn_borrow() {
    let source = "fn peek(p: i64) -> i64 { return mem_read_i64(p, 0) } \
         fn main() { var x: i64 = 1; \
         if 1 < 2 { let t: i64 = thread_spawn(peek, (&x) as i64); } \
         x = 2 }";
    let found = codes(source);
    assert!(
        found.iter().any(|line| line.starts_with("E0420")),
        "expected E0420, got {found:?}"
    );
    assert!(
        !found.iter().any(|line| line.starts_with("E0435")),
        "stale thread borrow after scope exit: {found:?}"
    );
}

#[test]
fn try_operator_early_exit_keeps_cleanup() {
    let source = "fn fail(flag: bool) -> Result<i64, i64> { \
         if flag { return Result::<i64, i64>.Err(5) } \
         return Result::<i64, i64>.Ok(1) } \
         fn work(flag: bool) -> Result<i64, i64> { \
         let p: i64 = mem_alloc(8); if p == 0 { return Result::<i64, i64>.Err(2) } \
         let v: i64 = fail(flag)?; \
         return Result::<i64, i64>.Ok(v) } fn main() { }";
    let found = loaded_codes(source);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
    let manual = "fn fail(flag: bool) -> Result<i64, i64> { \
         if flag { return Result::<i64, i64>.Err(5) } \
         return Result::<i64, i64>.Ok(1) } \
         fn work(flag: bool) -> Result<i64, i64> { \
         let p: i64 = mem_alloc(8); if p == 0 { return Result::<i64, i64>.Err(2) } \
         let v: i64 = fail(flag)?; mem_free(p); \
         return Result::<i64, i64>.Ok(v) } fn main() { }";
    let found = loaded_codes(manual);
    assert!(
        found.iter().any(|line| line.starts_with("E0413")),
        "expected E0413, got {found:?}"
    );
}
