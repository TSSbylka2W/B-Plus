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
    assert!(found.is_empty(), "expected acceptance, got {found:?}");
}

fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|line| line.starts_with(expected)),
        "expected {expected}, got {found:?}"
    );
}

#[test]
fn scoped_threads_accept_parent_local_borrows() {
    accepts(
        "fn bump(p: i64) -> i64 { let st: i64 = mem_write_i64(p, 0, 7); if st < 0 { return st } return 0 } fn main() { var x: i64 = 1; let t: i64 = thread_spawn(bump, (&mut x) as i64); let j: i64 = thread_join(t); print_i64(x + j) }",
    );
    accepts(
        "fn peek(p: i64) -> i64 { return mem_read_i64(p, 0) } fn main() { var x: i64 = 1; let a: i64 = thread_spawn(peek, (&x) as i64); let b: i64 = thread_spawn(peek, (&x) as i64); let j: i64 = thread_join(a) + thread_join(b); print_i64(j) }",
    );
}

#[test]
fn scoped_threads_reject_concurrent_writes() {
    rejects(
        "fn bump(p: i64) -> i64 { let st: i64 = mem_write_i64(p, 0, 7); if st < 0 { return st } return 0 } fn peek(p: i64) -> i64 { return mem_read_i64(p, 0) } fn main() { var x: i64 = 1; let a: i64 = thread_spawn(bump, (&mut x) as i64); let b: i64 = thread_spawn(peek, (&x) as i64); let j: i64 = thread_join(a) + thread_join(b); print_i64(j) }",
        "E0435",
    );
    rejects(
        "fn main() { var x: i64 = 1; let a: i64 = thread_spawn(peek, (&x) as i64); x = 2; let j: i64 = thread_join(a); print_i64(j) } fn peek(p: i64) -> i64 { return mem_read_i64(p, 0) }",
        "E0435",
    );
    rejects(
        "fn main() { var x: i64 = 1; let a: i64 = thread_spawn(peek, (&mut x) as i64); let y: i64 = x; let j: i64 = thread_join(a) + y; print_i64(j) } fn peek(p: i64) -> i64 { return mem_read_i64(p, 0) }",
        "E0435",
    );
}

#[test]
fn scoped_threads_track_raw_pointer_allocations() {
    accepts(
        "fn fill(p: i64) -> i64 { let st: i64 = mem_write_u8(p, 0, 7); if st < 0 { return st } return 0 } fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let t: i64 = thread_spawn(fill, p); let r: i64 = thread_join(t); let v: i64 = mem_read_u8(p, 0); mem_free(p); print_i64(v + r) }",
    );
    accepts(
        "fn peek(p: i64) -> i64 { return mem_read_u8(p, 0) } fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let a: i64 = thread_spawn(peek, p); let b: i64 = thread_spawn(peek, p); let v: i64 = mem_read_u8(p, 0); let r: i64 = thread_join(a) + thread_join(b); mem_free(p); print_i64(v + r) }",
    );
    rejects(
        "fn fill(p: i64) -> i64 { let st: i64 = mem_write_u8(p, 0, 7); if st < 0 { return st } return 0 } fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let t: i64 = thread_spawn(fill, p); let v: i64 = mem_read_u8(p, 0); let r: i64 = thread_join(t); mem_free(p); print_i64(v + r) }",
        "E0435",
    );
    rejects(
        "fn peek(p: i64) -> i64 { return mem_read_u8(p, 0) } fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let t: i64 = thread_spawn(peek, p); let st: i64 = mem_write_u8(p, 0, 1); let r: i64 = thread_join(t); mem_free(p); print_i64(r + st) }",
        "E0435",
    );
    rejects(
        "fn fill(p: i64) -> i64 { let st: i64 = mem_write_u8(p, 0, 7); if st < 0 { return st } return 0 } fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let t: i64 = thread_spawn(fill, p); mem_free(p); let r: i64 = thread_join(t); print_i64(r) }",
        "E0435",
    );
    rejects(
        "fn fill(p: i64) -> i64 { let st: i64 = mem_write_u8(p, 0, 7); if st < 0 { return st } return 0 } fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let q: *u8 = p as *u8; let t: i64 = thread_spawn(fill, p); *q = 3; let r: i64 = thread_join(t); mem_free(p); print_i64(r) }",
        "E0435",
    );
}

#[test]
fn scoped_threads_reject_non_local_borrows() {
    rejects(
        "var G: i64 = 1 fn main() { let t: i64 = thread_spawn(peek, (&G) as i64); let j: i64 = thread_join(t); print_i64(j) } fn peek(p: i64) -> i64 { return mem_read_i64(p, 0) }",
        "E0435",
    );
}

#[test]
fn parallel_batch_accepts_immutable_shared_and_isolated_scratch() {
    accepts(
        r"
struct Database { base: i64 }
struct Scratch { acc: i64 }
fn work(index: i64, shared: &Database, scratch: &mut Scratch) -> i64 {
    scratch.acc = shared.base + index
    return scratch.acc
}
fn main() {
    let db: Database = Database { base: 10 }
    let result: i64 = parallel_batch(count: 4, workers: 2, shared: (&db) as i64, scratch_bytes: 64, step: work)
    print_i64(result)
}
",
    );
}

#[test]
fn parallel_batch_rejects_mutable_shared_data() {
    rejects(
        r"
struct Database { base: i64 }
struct Scratch { acc: i64 }
fn work(index: i64, shared: &Database, scratch: &mut Scratch) -> i64 {
    scratch.acc = shared.base + index
    return scratch.acc
}
fn main() {
    var db: Database = Database { base: 10 }
    let result: i64 = parallel_batch(count: 4, workers: 2, shared: (&mut db) as i64, scratch_bytes: 64, step: work)
    print_i64(result)
}
",
        "E0584",
    );
    rejects(
        r"
struct Database { base: i64 }
struct Scratch { acc: i64 }
fn work(index: i64, shared: &mut Database, scratch: &mut Scratch) -> i64 {
    scratch.acc = shared.base + index
    return scratch.acc
}
fn main() {
    let db: Database = Database { base: 10 }
    let result: i64 = parallel_batch(count: 4, workers: 2, shared: (&db) as i64, scratch_bytes: 64, step: work)
    print_i64(result)
}
",
        "E0584",
    );
}

#[test]
fn parallel_batch_rejects_step_shared_mutations() {
    rejects(
        r"
struct Database { base: i64 }
struct Scratch { acc: i64 }
fn work(index: i64, shared: i64, scratch: &mut Scratch) -> i64 {
    let status: i64 = mem_write_i64(shared, 0, index)
    if status < 0 { return status }
    scratch.acc = shared
    return scratch.acc
}
fn main() {
    let db: Database = Database { base: 10 }
    let result: i64 = parallel_batch(count: 4, workers: 2, shared: (&db) as i64, scratch_bytes: 64, step: work)
    print_i64(result)
}
",
        "E0584",
    );
    rejects(
        r"
var GLOBAL: i64 = 0
struct Database { base: i64 }
struct Scratch { acc: i64 }
fn work(index: i64, shared: &Database, scratch: &mut Scratch) -> i64 {
    GLOBAL = shared.base
    scratch.acc = GLOBAL + index
    return scratch.acc
}
fn main() {
    let db: Database = Database { base: 10 }
    let result: i64 = parallel_batch(count: 4, workers: 2, shared: (&db) as i64, scratch_bytes: 64, step: work)
    print_i64(result)
}
",
        "E0584",
    );
}

#[test]
fn parallel_batch_accepts_immutable_shared_data() {
    accepts(
        r"
struct Database { base: i64 }
struct Scratch { acc: i64 }
fn work(index: i64, shared: &Database, scratch: &mut Scratch) -> i64 {
    return shared.base + index + scratch.acc
}
fn main() {
    let db: Database = Database { base: 10 }
    var scratch: Scratch = Scratch { acc: 0 }
    let result: i64 = parallel_batch(count: 4, workers: 2, shared: (&db) as i64, scratch_bytes: 64, step: work)
    print_i64(result)
}
",
    );
}
