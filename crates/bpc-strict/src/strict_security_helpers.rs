use crate::check_strict;
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn codes(source: &str) -> Result<Vec<String>, String> {
    let program = parse_program(source, "test.bplus")
        .map_err(|error| format!("parse failed: {:?}", error.diagnostics()))?;
    let resolution = resolve_program(&program, "test.bplus")
        .map_err(|error| format!("resolve failed: {:?}", error.diagnostics()))?;
    let checked = check_program(&program, &resolution, "test.bplus")
        .map_err(|error| format!("type check failed: {:?}", error.diagnostics()))?;
    match check_strict(&program, &resolution, &checked, "test.bplus") {
        Ok(()) => Ok(Vec::new()),
        Err(error) => Ok(error
            .diagnostics()
            .iter()
            .map(|diagnostic| format!("{}: {}", diagnostic.id(), diagnostic.message()))
            .collect()),
    }
}

pub fn accepts(source: &str) {
    let found = codes(source).expect("strict check input must parse and type check");
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

pub fn rejects(source: &str, expected: &str) {
    let found = codes(source).expect("strict check input must parse and type check");
    assert!(
        found.iter().any(|code| code.starts_with(expected)),
        "expected {expected}, got {found:?}"
    );
}

const LISTEN: &str = "var listener: i64 = net_tcp_listen(0); if listener < 0 { print_i64(listener) } let set: i64 = net_set_timeout(listener, 5000); if set < 0 { print_i64(set) } var s: i64 = net_tcp_accept(listener); if s < 0 { print_i64(s) } let sset: i64 = net_set_timeout(s, 5000); if sset < 0 { print_i64(sset) }";

pub fn socket_program(body: &str) -> String {
    format!(
        "fn main() {{ {LISTEN} {body} let c: i64 = net_close(s); if c < 0 {{ print_i64(c) }} let d: i64 = net_close(listener); if d < 0 {{ print_i64(d) }} }}"
    )
}
