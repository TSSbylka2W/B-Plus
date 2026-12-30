use bpc_parser::load_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn ids(source: &str) -> Vec<String> {
    let program = load_program(source, "test.bplus").expect("parse");
    let resolution = resolve_program(&program, "test.bplus").expect("resolve");
    let checked = check_program(&program, &resolution, "test.bplus").expect("type check");
    crate::check_hard_style(&program, &resolution, &checked, "test.bplus")
        .into_iter()
        .map(|diagnostic| diagnostic.id().to_owned())
        .collect()
}

fn has(source: &str, code: &str) -> bool {
    ids(source).iter().any(|item| item == code)
}

#[test]
fn socket_configuration_and_constant_chunks_inside_network_loops_are_rejected() {
    let config = "fn send_loop(sock: i64, buf: i64) -> i64 { var offset: i64 = 0; while offset < 4 { let set: i64 = net_set_timeout(sock, 1); let sent: i64 = net_send(socket: sock, buffer: buf + offset, length: 4 - offset); offset += sent } return offset } fn main() { print_i64(send_loop(sock: 1, buf: 0)) }";
    assert!(has(config, "E0563"));
    let chunk = "fn send_loop(sock: i64, buf: i64) -> i64 { var offset: i64 = 0; while offset < 4 { let sent: i64 = net_send(socket: sock, buffer: buf + offset, length: 4 - offset); offset += 64 } return offset } fn main() { print_i64(send_loop(sock: 1, buf: 0)) }";
    assert!(has(chunk, "E0563"));
    let clean = "fn send_loop(sock: i64, buf: i64) -> i64 { let set: i64 = net_set_timeout(sock, 1); if set < 0 { return -1 } var offset: i64 = 0; while offset < 4 { let sent: i64 = net_send(socket: sock, buffer: buf + offset, length: 4 - offset); if sent <= 0 { return -1 } offset += sent } return offset } fn main() { print_i64(send_loop(sock: 1, buf: 0)) }";
    assert!(!has(clean, "E0563"));
}

#[test]
fn unconditional_idle_counter_in_network_loop_is_rejected() {
    let bad = "fn recv_loop(sock: i64, buf: i64) -> i64 { var total: i64 = 0; var steps: i64 = 0; while total < 4 { let got: i64 = net_recv(socket: sock, buffer: buf + total, length: 4 - total); if got > 0 { total += got } else if got == -2 { } steps += 1 } return total } fn main() { print_i64(recv_loop(sock: 1, buf: 0)) }";
    assert!(has(bad, "E0564"));
    let clean = "fn recv_loop(sock: i64, buf: i64) -> i64 { var total: i64 = 0; var idle_steps: i64 = 0; while total < 4 { let got: i64 = net_recv(socket: sock, buffer: buf + total, length: 4 - total); if got > 0 { total += got; idle_steps = 0 } else if got == -2 { idle_steps += 1 } else { return -1 } } return total } fn main() { print_i64(recv_loop(sock: 1, buf: 0)) }";
    assert!(!has(clean, "E0564"));
}

#[test]
fn hand_written_ipv4_masks_and_missing_upper_bounds_are_rejected() {
    let mask = "fn is_private(addr: i64) -> bool { return (addr & 4278190080) == 167772160 } fn main() { print_bool(is_private(addr: 1)) }";
    assert!(has(mask, "E0565"));
    let lower = "fn check_addr(addr: i64) -> bool { return addr >= 0 } fn main() { print_bool(check_addr(addr: 1)) }";
    assert!(has(lower, "E0565"));
    let bounded = "fn check_addr(addr: i64) -> bool { return addr >= 0 && addr <= 4294967295 } fn main() { print_bool(check_addr(addr: 1)) }";
    assert!(!has(bounded, "E0565"));
}

#[test]
fn network_io_requires_buffer_address_validation() {
    let bad = "fn send_once(sock: i64, buf: i64) -> i64 { let sent: i64 = net_send(socket: sock, buffer: buf, length: 8); return sent } fn main() { print_i64(send_once(sock: 1, buf: 2)) }";
    assert!(has(bad, "E0566"));
    let clean = "fn send_once(sock: i64, buf: i64) -> i64 { if buf == 0 { return -1 } let sent: i64 = net_send(socket: sock, buffer: buf, length: 8); return sent } fn main() { print_i64(send_once(sock: 1, buf: 2)) }";
    assert!(!has(clean, "E0566"));
}

#[test]
fn ambiguous_eof_branch_in_network_loop_is_rejected() {
    let bad = "fn drain(sock: i64, buf: i64) -> i64 { var total: i64 = 0; var idle: i64 = 0; while total < 4 { let got: i64 = net_recv(socket: sock, buffer: buf + total, length: 4 - total); if got == 0 { idle += 1 } else { total += got } } return total } fn main() { print_i64(drain(sock: 1, buf: 0)) }";
    assert!(has(bad, "E0567"));
    let clean = "fn drain(sock: i64, buf: i64) -> i64 { var total: i64 = 0; var idle: i64 = 0; while total < 4 { let got: i64 = net_recv(socket: sock, buffer: buf + total, length: 4 - total); if got == 0 { return -1 } if got > 0 { total += got; idle = 0 } else if got == -2 { idle += 1 } else { return -1 } } return total } fn main() { print_i64(drain(sock: 1, buf: 0)) }";
    assert!(!has(clean, "E0567"));
}
