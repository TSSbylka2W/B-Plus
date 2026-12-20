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
            .map(|diagnostic| {
                format!(
                    "{}: {} at {:?}",
                    diagnostic.id(),
                    diagnostic.message(),
                    diagnostic.span()
                )
            })
            .collect(),
    }
}

pub fn accepts(source: &str) {
    let found = codes(source);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

pub fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|code| code.starts_with(expected)),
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
fn lock_and_network_wait_are_mutually_exclusive() {
    rejects(
        &socket_program(
            "mutex_lock(M) let r: i64 = net_send(s, 0, 4) if r == 4 { } mutex_unlock(M)",
        ),
        "E0418",
    );
    rejects(
        &socket_program(
            "mutex_lock(M) let r: i64 = wait_net(s) mutex_unlock(M) if r < 0 { return }",
        )
        .replace(
            "fn main()",
            "fn wait_net(fd: i64) -> i64 { return net_recv(fd, 0, 4) } fn main()",
        ),
        "E0418",
    );
    accepts(&socket_program(
        "mutex_lock(M) mutex_unlock(M) let r: i64 = net_send(s, 0, 4) if r == 4 { } else { print_i64(r) }",
    ));
}

#[test]
fn sends_must_be_completed_on_every_path() {
    accepts(&socket_program(
        "let r: i64 = net_send(s, 0, 4) if r == 4 { } else { print_i64(r) }",
    ));
    rejects(
        &socket_program("let r: i64 = net_send(s, 0, 4) if r < 0 { return }"),
        "E0419",
    );
    rejects(
        &socket_program("let r: i64 = net_send(s, 0, 4) if r == 3 { } else { print_i64(r) }"),
        "E0419",
    );
    let close_early = format!(
        "var M: i64 = 0 fn main() {{ {LISTEN} let r: i64 = net_send(s, 0, 4) if r < 0 {{ print_i64(r) }} let c: i64 = net_close(s); if c < 0 {{ print_i64(c) }} let l: i64 = net_close(listener); if l < 0 {{ print_i64(l) }} }}"
    );
    rejects(&close_early, "E0419");
}

#[test]
fn send_obligation_tracks_buffer_free() {
    let source = format!(
        "fn main() {{ {LISTEN} let buf: i64 = mem_alloc(8); if buf == 0 {{ return }} let r: i64 = net_send(s, buf, 4); if r < 0 {{ print_i64(r) }} mem_free(buf) let c: i64 = net_close(s); if c < 0 {{ print_i64(c) }} let d: i64 = net_close(listener); if d < 0 {{ print_i64(d) }} }}"
    );
    rejects(&source, "E0419");
}

#[test]
fn task_objects_must_be_joined() {
    rejects(
        "fn work() -> i64 { return 0 } fn main() { let t: i64 = thread_spawn(work, 0) }",
        "E0420",
    );
    accepts(
        "fn work() -> i64 { return 0 } fn main() { let t: i64 = thread_spawn(work, 0); thread_join(t) }",
    );
}

#[test]
fn allocation_and_buffer_sizes_are_bounded() {
    rejects(
        "fn main() { let p: i64 = mem_alloc(20000000); if p == 0 { return } mem_free(p) }",
        "E0421",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(16777217); if p == 0 { return } mem_free(p) }",
        "E0421",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc_zeroed(20000000); if p == 0 { return } mem_free(p) }",
        "E0421",
    );
    accepts("fn main() { let p: i64 = mem_alloc(16777216); if p == 0 { return } mem_free(p) }");
    accepts(
        "fn main() { let p: i64 = mem_alloc_zeroed(16777216); if p == 0 { return } mem_free(p) }",
    );
    rejects(
        "fn f(x: i64) { let p: i64 = mem_alloc(x); if p == 0 { return } mem_free(p) } fn main() { }",
        "E0421",
    );
    rejects(
        &socket_program(
            "let r: i64 = net_send(s, 0, 1048577); if r == 1048577 { } else { print_i64(r) }",
        ),
        "E0421",
    );
    rejects(
        &socket_program("let r: i64 = net_recv(s, 0, 1048577); if r < 0 { return }"),
        "E0421",
    );
    accepts(&socket_program(
        "let r: i64 = net_send(s, 0, 1048576); if r == 1048576 { } else { print_i64(r) }",
    ));
}

#[test]
fn network_waits_require_valid_timeouts() {
    rejects(
        "fn main() { var fd: i64 = net_tcp_connect(80); if fd < 0 { print_i64(fd) } let c: i64 = net_close(fd); if c < 0 { print_i64(c) } }",
        "E0422",
    );
    rejects(
        "fn main() { var fd: i64 = net_tcp_connect_timeout(80, 0); if fd < 0 { print_i64(fd) } let c: i64 = net_close(fd); if c < 0 { print_i64(c) } }",
        "E0422",
    );
    rejects(
        "fn main() { var fd: i64 = net_tcp_connect_timeout(80, 600001); if fd < 0 { print_i64(fd) } let c: i64 = net_close(fd); if c < 0 { print_i64(c) } }",
        "E0422",
    );
    rejects(
        "fn main() { var listener: i64 = net_tcp_listen(0); if listener < 0 { print_i64(listener) } var s: i64 = net_tcp_accept(listener); if s < 0 { print_i64(s) } let c: i64 = net_close(s); if c < 0 { print_i64(c) } let d: i64 = net_close(listener); if d < 0 { print_i64(d) } }",
        "E0422",
    );
    accepts(
        "fn main() { var fd: i64 = net_tcp_connect_timeout(80, 600000); if fd < 0 { print_i64(fd) } let set: i64 = net_set_timeout(fd, 5000); if set < 0 { print_i64(set) } let c: i64 = net_close(fd); if c < 0 { print_i64(c) } }",
    );
    accepts(
        "fn main() { var fd: i64 = net_tcp_listen(0); if fd < 0 { print_i64(fd) } let set: i64 = net_set_timeout(fd, 1); if set < 0 { print_i64(set) } let c: i64 = net_close(fd); if c < 0 { print_i64(c) } }",
    );
}

fn iocp_program(body: &str) -> String {
    format!(
        "fn main() {{ let iocp: i64 = net_iocp_create(); if iocp < 0 {{ return }} let buf: i64 = mem_alloc(64); if buf == 0 {{ let c: i64 = net_close(iocp); if c < 0 {{ print_i64(c) }} return }} {body} let c: i64 = net_close(iocp); if c < 0 {{ print_i64(c) }} }}"
    )
}

#[test]
fn kernel_buffers_stay_valid_until_completion() {
    accepts(&iocp_program(
        "let started: i64 = net_iocp_recv(iocp, buf, 32); if started < 0 { print_i64(started) } let w: i64 = net_iocp_wait(iocp, 0, 1000); if w == 1 { } else { print_i64(w) } mem_free(buf)",
    ));
    rejects(
        &iocp_program(
            "let started: i64 = net_iocp_recv(iocp, buf, 32); if started < 0 { print_i64(started) } mem_free(buf)",
        ),
        "E0423",
    );
    rejects(
        &iocp_program(
            "let started: i64 = net_iocp_send(iocp, buf, 32); if started < 0 { print_i64(started) }",
        ),
        "E0423",
    );
    rejects(
        &iocp_program(
            "let started: i64 = net_iocp_recv(iocp, buf, 32); if started < 0 { print_i64(started) } let second: i64 = net_iocp_send(iocp, buf, 16); if second < 0 { print_i64(second) } let w: i64 = net_iocp_wait(iocp, 0, 1000); if w == 1 { } else { print_i64(w) } mem_free(buf)",
        ),
        "E0423",
    );
    rejects(
        &iocp_program(
            "let started: i64 = net_iocp_recv(iocp, buf, 32); if started < 0 { print_i64(started) } let early: i64 = net_close(iocp); if early < 0 { print_i64(early) }",
        ),
        "E0423",
    );
}

fn uring_program(body: &str) -> String {
    format!(
        "fn main() {{ let ring: i64 = io_uring_create(64); if ring < 0 {{ return }} let buf: i64 = mem_alloc(64); if buf == 0 {{ let c: i64 = io_uring_close(ring); if c < 0 {{ print_i64(c) }} return }} let fd: i64 = 3; {body} let c: i64 = io_uring_close(ring); if c < 0 {{ print_i64(c) }} }}"
    )
}

#[test]
fn in_flight_buffers_cannot_be_reused_early() {
    rejects(
        &iocp_program(
            "let started: i64 = net_iocp_recv(iocp, buf, 32); if started < 0 { print_i64(started) } let touched: i64 = mem_write_u8(buf, 0, 1); if touched < 0 { print_i64(touched) } let w: i64 = net_iocp_wait(iocp, 0, 1000); if w == 1 { } else { print_i64(w) } mem_free(buf)",
        ),
        "E0428",
    );
    rejects(
        &uring_program(
            "let started: i64 = io_uring_recv(ring, fd, buf, 32); if started < 0 { print_i64(started) } let read: i64 = mem_read_u8(buf, 0); print_i64(read); let w: i64 = io_uring_wait(ring, 1000); if w == 1 { } else { print_i64(w) } mem_free(buf)",
        ),
        "E0428",
    );
    accepts(&iocp_program(
        "let started: i64 = net_iocp_recv(iocp, buf, 32); if started < 0 { print_i64(started) } let w: i64 = net_iocp_wait(iocp, 0, 1000); if w == 1 { let read: i64 = mem_read_u8(buf, 0); print_i64(read) } else { print_i64(w) } mem_free(buf)",
    ));
}

#[test]
fn io_uring_buffers_stay_valid_until_completion() {
    accepts(&uring_program(
        "let started: i64 = io_uring_recv(ring, fd, buf, 32); if started < 0 { print_i64(started) } let w: i64 = io_uring_wait(ring, 1000); if w == 1 { } else { print_i64(w) } mem_free(buf)",
    ));
    rejects(
        &uring_program(
            "let started: i64 = io_uring_recv(ring, fd, buf, 32); if started < 0 { print_i64(started) } mem_free(buf)",
        ),
        "E0423",
    );
    rejects(
        &uring_program(
            "let started: i64 = io_uring_recv(ring, fd, buf, 32); if started < 0 { print_i64(started) } let early: i64 = io_uring_close(ring); if early < 0 { print_i64(early) }",
        ),
        "E0423",
    );
    rejects(
        &uring_program(
            "let started: i64 = io_uring_recv(ring, fd, buf, 32); if started < 0 { print_i64(started) } let second: i64 = io_uring_send(ring, fd, buf, 16); if second < 0 { print_i64(second) } let w: i64 = io_uring_wait(ring, 1000); if w == 1 { } else { print_i64(w) } mem_free(buf)",
        ),
        "E0423",
    );
    rejects(
        &uring_program(
            "let started: i64 = io_uring_recv(ring, fd, buf, 32); if started < 0 { print_i64(started) } let w: i64 = io_uring_wait(ring, 0); if w == 1 { } else { print_i64(w) } mem_free(buf)",
        ),
        "E0422",
    );
}

#[test]
fn kernel_wait_requires_a_bounded_timeout() {
    rejects(
        &iocp_program(
            "let started: i64 = net_iocp_recv(iocp, buf, 32); if started < 0 { print_i64(started) } let w: i64 = net_iocp_wait(iocp, 0, 0); if w == 1 { } else { print_i64(w) } mem_free(buf)",
        ),
        "E0422",
    );
}
