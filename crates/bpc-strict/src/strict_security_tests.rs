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

const LISTEN: &str = "var listener: i64 = net_tcp_listen(0); if listener < 0 { print_i64(listener) } let set: i64 = net_set_timeout(listener, 5000); if set < 0 { print_i64(set) } var s: i64 = net_tcp_accept(listener); if s < 0 { print_i64(s) } let sset: i64 = net_set_timeout(s, 5000); if sset < 0 { print_i64(sset) }";

fn socket_program(body: &str) -> String {
    format!(
        "fn main() {{ {LISTEN} {body} let c: i64 = net_close(s); if c < 0 {{ print_i64(c) }} let d: i64 = net_close(listener); if d < 0 {{ print_i64(d) }} }}"
    )
}

#[test]
fn network_data_is_tainted_until_sanitized() {
    let sink = "let buf: i64 = mem_alloc(64); if buf == 0 { return } let n: i64 = net_recv(s, buf, 32); if n <= 0 { mem_free(buf); return } let w: i64 = write_file(\"x\", buf as string); if w < 0 { print_i64(w) } mem_free(buf)";
    rejects(&socket_program(sink), "E0460");
    let clean = "let buf: i64 = mem_alloc(64); if buf != 0 { let n: i64 = net_recv(s, buf, 32); if n > 0 { let text: string = sanitize_string(buf as string); let w: i64 = write_file(\"x\", text); if w < 0 { print_i64(w) } } else { let freed: i64 = mem_free(buf); if freed < 0 { print_i64(freed) } } }";
    accepts(&socket_program(clean));
    rejects(
        "fn main() { let fd: i64 = net_tcp_listen(0); if fd < 0 { return } let buf: i64 = mem_alloc(64); if buf == 0 { return } let n: i64 = net_recv(fd, buf, 32); if n <= 0 { mem_free(buf); return } let r: i64 = file_open(buf as string, 0); if r < 0 { print_i64(r) } mem_free(buf); let c: i64 = net_close(fd); if c < 0 { print_i64(c) } }",
        "E0460",
    );
}

#[test]
fn secret_buffers_cannot_reach_network() {
    rejects(
        "fn main() { var fd: i64 = 3; let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let r: i64 = net_udp_send_to(fd, p, 8, 53); if r == 8 { } else { print_i64(r) } mem_free_secret(p, 16) }",
        "E0461",
    );
    rejects(
        "fn main() { var fd: i64 = 3; let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let r: i64 = net_send(fd, p, 8); if r == 8 { } else { print_i64(r) } mem_free_secret(p, 16) }",
        "E0461",
    );
    accepts(
        "fn main() { var fd: i64 = 3; let set: i64 = net_set_timeout(fd, 1000); if set < 0 { return } let p: i64 = mem_alloc(16); if p == 0 { return } let r: i64 = net_send(fd, p, 8); if r == 8 { } else { print_i64(r) } mem_free(p) }",
    );
}

#[test]
fn heap_budget_is_checked_per_function() {
    accepts(
        "#[heap_budget(64)] fn f() -> i64 { let p: i64 = mem_alloc(32); if p == 0 { return 0 } mem_free(p); return 1 } fn main() { print_i64(f()) }",
    );
    rejects(
        "#[heap_budget(16)] fn f() -> i64 { let p: i64 = mem_alloc(32); if p == 0 { return 0 } mem_free(p); return 1 } fn main() { print_i64(f()) }",
        "E0462",
    );
    rejects(
        "#[heap_budget(0)] fn f() -> i64 { return 1 } fn main() { print_i64(f()) }",
        "E0462",
    );
    rejects(
        "#[heap_budget(64)] fn f(n: i64) -> i64 { let p: i64 = mem_alloc(n); if p == 0 { return 0 } mem_free(p); return 1 } fn main() { print_i64(f(8)) }",
        "E0462",
    );
    rejects(
        "#[heap_budget(64)] fn f(n: i64) -> i64 { var i: i64 = 0; while i < n { let p: i64 = mem_alloc(8); if p == 0 { return 0 } mem_free(p); i += 1 } return 0 } fn main() { print_i64(f(4)) }",
        "E0462",
    );
}

#[test]
fn outbound_local_endpoints_require_local_capability() {
    rejects(
        "fn client(cap: Net) { let fd: i64 = net_tcp_connect_timeout(80, 1000); if fd < 0 { return } let c: i64 = net_close(fd); if c < 0 { return } } fn main() { }",
        "E0463",
    );
    accepts(
        "fn client(cap: Net, local: NetLocal) { let fd: i64 = net_tcp_connect_timeout(80, 1000); if fd < 0 { print_i64(fd) } let c: i64 = net_close(fd); if c < 0 { return } } fn main() { }",
    );
    rejects(
        "fn sender(cap: Net) { let fd: i64 = net_udp_bind(0); if fd < 0 { return } let p: i64 = mem_alloc(8); if p == 0 { let c: i64 = net_close(fd); if c < 0 { return } return } let r: i64 = net_udp_send_to(fd, p, 4, 53); if r == 4 { } else { print_i64(r) } mem_free(p); let c: i64 = net_close(fd); if c < 0 { print_i64(c) } } fn main() { }",
        "E0463",
    );
    accepts(
        "fn sender(cap: Net, local: NetLocal) { let fd: i64 = net_udp_bind(0); if fd < 0 { print_i64(fd) } let set: i64 = net_set_timeout(fd, 1000); if set < 0 { print_i64(set) } let p: i64 = mem_alloc(8); if p == 0 { let c: i64 = net_close(fd); if c < 0 { return } return } let r: i64 = net_udp_send_to(fd, p, 4, 53); if r == 4 { } else { print_i64(r) } mem_free(p); let c: i64 = net_close(fd); if c < 0 { print_i64(c) } } fn main() { }",
    );
}

#[test]
fn raw_network_and_csprng_are_bounded_and_privileged() {
    rejects(
        "fn sniff(cap: Net) { let h: i64 = raw_net_open(0); if h < 0 { return } let c: i64 = raw_net_close(h); if c < 0 { return } } fn main() { }",
        "E0430",
    );
    accepts(
        "fn sniff(cap: NetRaw) { let h: i64 = raw_net_open(0); if h < 0 { return } let c: i64 = raw_net_close(h); if c < 0 { print_i64(c) } } fn main() { sniff(cap_net_raw()) }",
    );
    accepts(
        "fn sniff(cap: NetRaw) { let h: i64 = raw_net_open(0); if h < 0 { return } let buf: i64 = mem_alloc(64); if buf == 0 { let c: i64 = raw_net_close(h); if c < 0 { return } return } let n: i64 = raw_net_recv(h, buf, 64, 1000); if n < 0 { print_i64(n) } mem_free(buf); let c: i64 = raw_net_close(h); if c < 0 { print_i64(c) } } fn main() { }",
    );
    rejects(
        "fn sniff(cap: NetRaw) { let h: i64 = raw_net_open(0); if h < 0 { return } let buf: i64 = mem_alloc(64); if buf == 0 { let c: i64 = raw_net_close(h); if c < 0 { return } return } let n: i64 = raw_net_recv(h, buf, 1048577, 1000); if n < 0 { print_i64(n) } mem_free(buf); let c: i64 = raw_net_close(h); if c < 0 { print_i64(c) } } fn main() { }",
        "E0421",
    );
    rejects(
        "fn sniff(cap: NetRaw) { let h: i64 = raw_net_open(0); if h < 0 { return } let buf: i64 = mem_alloc(64); if buf == 0 { let c: i64 = raw_net_close(h); if c < 0 { return } return } let n: i64 = raw_net_recv(h, buf, 64, 0); if n < 0 { print_i64(n) } mem_free(buf); let c: i64 = raw_net_close(h); if c < 0 { print_i64(c) } } fn main() { }",
        "E0422",
    );
    accepts(
        "fn main() { let buf: i64 = mem_alloc(32); if buf == 0 { return } let r: i64 = csprng_fill(buf, 32); if r < 0 { print_i64(r) } mem_free(buf) }",
    );
    rejects(
        "fn main() { let buf: i64 = mem_alloc(32); if buf == 0 { return } let r: i64 = csprng_fill(buf, 1048577); if r < 0 { print_i64(r) } mem_free(buf) }",
        "E0421",
    );
}

#[test]
fn secret_constant_time_compare_is_the_only_secret_comparison() {
    accepts(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let q: i64 = mem_alloc(16); if q == 0 { mem_free(p); return } mem_mark_secret(p); mem_mark_secret(q); let eq: bool = secret_eq_ct(p, q, 16); if eq { print_i64(1) } mem_free_secret(p, 16); mem_free_secret(q, 16) }",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let b: i64 = mem_read_u8(p, 0); if b > 65 { print_i64(1) } mem_free_secret(p, 16) }",
        "E0434",
    );
}

#[test]
fn secret_branching_reports_e0464_across_functions_and_structs() {
    rejects(
        "struct Boxed { value: i64 } fn identity(x: i64) -> i64 { return x } fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let b: i64 = mem_read_u8(p, 0); let boxed: Boxed = Boxed { value: identity(b) }; if boxed.value == 65 { print_i64(1) } mem_free_secret(p, 16) }",
        "E0464",
    );
    accepts(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let q: i64 = mem_alloc(16); if q == 0 { mem_free(p); return } mem_mark_secret(p); mem_mark_secret(q); let eq: bool = mem_eq_secret(p, q, 16); if eq { print_i64(1) } mem_free_secret(p, 16); mem_free_secret(q, 16) }",
    );
}

#[test]
fn nonce_buffers_are_consumed_once() {
    accepts(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let r: i64 = csprng_fill(p, 16); if r < 0 { mem_free(p); return } let c: i64 = nonce_consume(p, 16); if c < 0 { print_i64(c) } mem_free(p) }",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let r: i64 = csprng_fill(p, 16); if r < 0 { mem_free(p); return } let a: i64 = nonce_consume(p, 16); if a < 0 { print_i64(a) } let b: i64 = nonce_consume(p, 16); if b < 0 { print_i64(b) } mem_free(p) }",
        "E0465",
    );
    rejects(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let c: i64 = nonce_consume(p, 16); if c < 0 { print_i64(c) } mem_free(p) }",
        "E0465",
    );
    accepts(
        "fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } let a: i64 = csprng_fill(p, 16); if a < 0 { mem_free(p); return } let b: i64 = nonce_consume(p, 16); if b < 0 { mem_free(p); return } let c: i64 = csprng_fill(p, 16); if c < 0 { mem_free(p); return } let d: i64 = nonce_consume(p, 16); if d < 0 { print_i64(d) } mem_free(p) }",
    );
}

#[test]
fn taint_slice_requires_bounds_proof_and_clears_only_checked_data() {
    let guarded = "let buf: i64 = mem_alloc(64); if buf != 0 { let n: i64 = net_recv(s, buf, 32); if n <= 0 { let freed: i64 = mem_free(buf); if freed < 0 { print_i64(freed) } } else { if n < 4 { let freed: i64 = mem_free(buf); if freed < 0 { print_i64(freed) } } else { let ok: i64 = taint_slice_checked(buf, 0, 4, n); if ok < 0 { let freed: i64 = mem_free(buf); if freed < 0 { print_i64(freed) } } else { let w: i64 = write_file(\"x\", buf as string); if w < 0 { print_i64(w) } } } } }";
    accepts(&socket_program(guarded));
    let unguarded = "let buf: i64 = mem_alloc(64); if buf == 0 { return } let n: i64 = net_recv(s, buf, 32); if n <= 0 { mem_free(buf); return } let ok: i64 = taint_slice_checked(buf, 0, 4, n); if ok < 0 { mem_free(buf); return } let w: i64 = write_file(\"x\", buf as string); if w < 0 { print_i64(w) } mem_free(buf)";
    rejects(&socket_program(unguarded), "E0421");
    let overflow = "let buf: i64 = mem_alloc(64); if buf == 0 { return } let n: i64 = net_recv(s, buf, 32); if n <= 0 { mem_free(buf); return } let ok: i64 = taint_slice_checked(buf, 4096, 4, n); if ok < 0 { mem_free(buf); return } let w: i64 = write_file(\"x\", buf as string); if w < 0 { print_i64(w) } mem_free(buf)";
    rejects(&socket_program(overflow), "E0421");
}

#[test]
fn hot_path_and_pin_core_are_validated() {
    rejects(
        "#[pin_core(64)] fn f() -> i64 { return 1 } fn main() { print_i64(f()) }",
        "E0466",
    );
    rejects(
        "#[pin_core] fn f() -> i64 { return 1 } fn main() { print_i64(f()) }",
        "E0466",
    );
    rejects(
        "#[hot_path(1)] fn f() -> i64 { return 1 } fn main() { print_i64(f()) }",
        "E0466",
    );
    accepts("#[hot_path] fn f() -> i64 { return 1 } fn main() { print_i64(f()) }");
    accepts("#[pin_core(3)] fn f() -> i64 { return 1 } fn main() { print_i64(f()) }");
    rejects(
        "#[hot_path] fn f() -> i64 { let p: i64 = mem_alloc(8); if p == 0 { return 0 } mem_free(p); return 1 } fn main() { print_i64(f()) }",
        "E0513",
    );
}

#[test]
fn kernel_bypass_requires_raw_capability_and_bounded_arguments() {
    rejects(
        "fn worker(cap: Net) { let h: i64 = af_xdp_open(0); if h < 0 { return } let c: i64 = af_xdp_close(h); if c < 0 { return } } fn main() { }",
        "E0430",
    );
    rejects(
        "fn worker(cap: Net) { let h: i64 = rio_open(0); if h < 0 { return } let c: i64 = rio_close(h); if c < 0 { return } } fn main() { }",
        "E0430",
    );
    let ring = "fn worker(cap: NetRaw) { let h: i64 = af_xdp_open(0); if h < 0 { return } let b: i64 = mem_alloc(64); if b == 0 { let c0: i64 = af_xdp_close(h); if c0 < 0 { return } return } let n: i64 = af_xdp_recv(h, b, 64, 1000); if n < 0 { print_i64(n) } mem_free(b); let c: i64 = af_xdp_close(h); if c < 0 { print_i64(c) } } fn main() { }";
    accepts(ring);
    rejects(
        &ring.replace("af_xdp_recv(h, b, 64, 1000)", "af_xdp_recv(h, b, 64, 0)"),
        "E0422",
    );
    rejects(
        &ring.replace(
            "af_xdp_recv(h, b, 64, 1000)",
            "af_xdp_recv(h, b, 1048577, 1000)",
        ),
        "E0421",
    );
}

#[test]
fn rio_buffers_stay_in_flight_until_rio_wait() {
    let base = "fn worker(cap: NetRaw) { let h: i64 = rio_open(0); if h < 0 { return } let b: i64 = mem_alloc(64); if b == 0 { let c0: i64 = rio_close(h); if c0 < 0 { return } return } let r: i64 = rio_recv(h, b, 64, 1000); if r < 0 { print_i64(r) } let w: i64 = rio_wait(h, 1000); if w == 1 { } else { print_i64(w) } mem_free(b); let c: i64 = rio_close(h); if c < 0 { print_i64(c) } } fn main() { }";
    accepts(base);
    let missing_wait = base.replace(
        "let w: i64 = rio_wait(h, 1000); if w == 1 { } else { print_i64(w) } ",
        "",
    );
    rejects(&missing_wait, "E0423");
    let double_submit = base.replace(
        "let r: i64 = rio_recv(h, b, 64, 1000); if r < 0 { print_i64(r) }",
        "let r: i64 = rio_recv(h, b, 64, 1000); if r < 0 { print_i64(r) } let r2: i64 = rio_recv(h, b, 64, 1000); if r2 < 0 { print_i64(r2) }",
    );
    rejects(&double_submit, "E0423");
    let bad_timeout = base.replace("rio_wait(h, 1000)", "rio_wait(h, 0)");
    rejects(&bad_timeout, "E0422");
}
#[test]
fn parser_and_strict_fuzz_corpus_never_panics() {
    let seeds = [
        "",
        "fn",
        "fn main(",
        "fn main() { let x: [999999999999999999999999]u8 = 0 }",
        "fn main() { let x = (((((((((((((((((",
        "struct S {",
        "state S { entry -> Missing }",
        "#[pin_core(64)] fn f() {}",
        "fn main() { let p = mem_alloc(0); if p != 0 { let n = net_recv(0, p, 1); taint_slice_checked(p, -1, 1, n) } }",
        "fn main() { nonce_consume(null, 0) }",
    ];
    for seed in seeds {
        if let Ok(program) = parse_program(seed, "fuzz.bplus")
            && let Ok(resolution) = resolve_program(&program, "fuzz.bplus")
            && let Ok(checked) = check_program(&program, &resolution, "fuzz.bplus")
        {
            let _ = check_strict(&program, &resolution, &checked, "fuzz.bplus");
        }
    }
    let alphabet = b"fn main(){}[]()<>:;,.+-*/&|!?#\"'\\\n\t0123456789abcxyz_";
    let alphabet_len = u64::try_from(alphabet.len()).unwrap_or(1);
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..300 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let mut text = String::new();
        for _ in 0..(state % 96) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let index = usize::try_from(state % alphabet_len).unwrap_or(0);
            text.push(char::from(alphabet.get(index).copied().unwrap_or(b' ')));
        }
        let _ = parse_program(&text, "fuzz.bplus");
    }
}
