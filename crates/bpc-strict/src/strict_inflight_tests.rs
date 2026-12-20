use super::strict_net_tests::{accepts, rejects};

fn iocp_pair_program(body: &str) -> String {
    format!(
        "fn main() {{ let iocp: i64 = net_iocp_create(); if iocp < 0 {{ return }} let a: i64 = mem_alloc(64); if a == 0 {{ let c: i64 = net_close(iocp); if c < 0 {{ print_i64(c) }} return }} let b: i64 = mem_alloc(64); if b == 0 {{ mem_free(a); let c: i64 = net_close(iocp); if c < 0 {{ print_i64(c) }} return }} {body} mem_free(a); mem_free(b); let c: i64 = net_close(iocp); if c < 0 {{ print_i64(c) }} }}"
    )
}

fn uring_pair_program(body: &str) -> String {
    format!(
        "fn main() {{ let ring: i64 = io_uring_create(64); if ring < 0 {{ return }} let a: i64 = mem_alloc(64); if a == 0 {{ let c: i64 = io_uring_close(ring); if c < 0 {{ print_i64(c) }} return }} let b: i64 = mem_alloc(64); if b == 0 {{ mem_free(a); let c: i64 = io_uring_close(ring); if c < 0 {{ print_i64(c) }} return }} let fd: i64 = 3; {body} mem_free(a); mem_free(b); let c: i64 = io_uring_close(ring); if c < 0 {{ print_i64(c) }} }}"
    )
}

#[test]
fn multiple_in_flight_buffers_complete_fifo() {
    let submits = "let r1: i64 = net_iocp_recv(iocp, a, 32); if r1 < 0 { print_i64(r1) } let r2: i64 = net_iocp_send(iocp, b, 32); if r2 < 0 { print_i64(r2) }";
    let waits = "let w1: i64 = net_iocp_wait(iocp, 0, 1000); if w1 == 1 { let va: i64 = mem_read_u8(a, 0); print_i64(va) } else { print_i64(w1) } let w2: i64 = net_iocp_wait(iocp, 0, 1000); if w2 == 1 { let vb: i64 = mem_read_u8(b, 0); print_i64(vb) } else { print_i64(w2) }";
    accepts(&iocp_pair_program(&format!("{submits} {waits}")));
    rejects(
        &iocp_pair_program(
            "let r1: i64 = net_iocp_recv(iocp, a, 32); if r1 < 0 { print_i64(r1) } let r2: i64 = net_iocp_send(iocp, b, 32); if r2 < 0 { print_i64(r2) } let w1: i64 = net_iocp_wait(iocp, 0, 1000); if w1 == 1 { let vb: i64 = mem_read_u8(b, 0); print_i64(vb) } else { print_i64(w1) } let w2: i64 = net_iocp_wait(iocp, 0, 1000); if w2 == 1 { let vb: i64 = mem_read_u8(b, 0); print_i64(vb) } else { print_i64(w2) }",
        ),
        "E0428",
    );
    rejects(
        &iocp_pair_program(
            "let r1: i64 = net_iocp_recv(iocp, a, 32); if r1 < 0 { print_i64(r1) } let r2: i64 = net_iocp_send(iocp, b, 32); if r2 < 0 { print_i64(r2) } let w: i64 = net_iocp_wait(iocp, 0, 1000); if w == 1 { print_i64(w) } mem_free(b)",
        ),
        "E0423",
    );
    let u_submits = "let r1: i64 = io_uring_recv(ring, fd, a, 32); if r1 < 0 { print_i64(r1) } let r2: i64 = io_uring_send(ring, fd, b, 32); if r2 < 0 { print_i64(r2) }";
    let u_waits = "let w1: i64 = io_uring_wait(ring, 1000); if w1 == 1 { let va: i64 = mem_read_u8(a, 0); print_i64(va) } else { print_i64(w1) } let w2: i64 = io_uring_wait(ring, 1000); if w2 == 1 { let vb: i64 = mem_read_u8(b, 0); print_i64(vb) } else { print_i64(w2) }";
    accepts(&uring_pair_program(&format!("{u_submits} {u_waits}")));
}
