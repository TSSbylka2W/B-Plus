use crate::check_strict;
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn parse_and_resolve(source: &str) -> (bpc_parser::ast::Program, bpc_resolver::Resolution) {
    let program = match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    };
    let resolution = match resolve_program(&program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    (program, resolution)
}

fn strict_codes(source: &str) -> Vec<String> {
    let (program, resolution) = parse_and_resolve(source);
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

fn typecheck_codes(source: &str) -> Vec<String> {
    let (program, resolution) = parse_and_resolve(source);
    match check_program(&program, &resolution, "test.bplus") {
        Ok(_) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    }
}

fn rejects_strict(source: &str, expected: &str) {
    let found = strict_codes(source);
    assert!(
        found.iter().any(|code| code == expected),
        "expected {expected}, got {found:?}"
    );
}

fn rejects_typecheck(source: &str, expected: &str) {
    let found = typecheck_codes(source);
    assert!(
        found.iter().any(|code| code == expected),
        "expected {expected}, got {found:?} for {source}"
    );
}

fn accepts(source: &str) {
    let found = strict_codes(source);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

#[test]
fn view_pointers_require_rooted_borrow_owner() {
    rejects_typecheck(
        "struct Packet { kind: i64, size: i64 } view struct PacketView { kind: i64, size: i64 } fn main() { let raw: i64 = 64; let view: *PacketView = raw as *PacketView; print_i64((*view).kind) }",
        "E0333",
    );
    rejects_typecheck(
        "struct Packet { kind: i64, size: i64 } view struct PacketView { kind: i64, size: i64 } fn main() { let view: *PacketView = (Packet { kind: 1, size: 2 }) as *PacketView; print_i64((*view).kind) }",
        "E0333",
    );
    rejects_typecheck(
        "struct Packet { kind: i64, size: i64 } view struct PacketView { kind: i64, size: i64 } fn make(source: *Packet) -> *PacketView { return source as *PacketView } fn main() { }",
        "E0333",
    );
    accepts(
        "struct Packet { kind: i64, size: i64 } view struct PacketView { kind: i64, size: i64 } fn main() { var packet = Packet { kind: 1, size: 2 }; let view: *PacketView = (&mut packet) as *PacketView; print_i64((*view).kind) }",
    );
}

#[test]
fn local_pointer_and_slice_escapes_are_rejected() {
    rejects_typecheck(
        "fn make() -> *i64 { var x: i64 = 5; return (&mut x) as *i64 } fn main() { }",
        "E0334",
    );
    rejects_typecheck(
        "fn make() -> *i64 { var x: i64 = 5; let p: *i64 = (&mut x) as *i64; let raw: i64 = p as i64; return raw as *i64 } fn main() { }",
        "E0334",
    );
    rejects_typecheck(
        "fn make() -> []i64 { var xs: [4]i64 = [1, 2, 3, 4]; return xs } fn main() { }",
        "E0334",
    );
    rejects_typecheck(
        "fn make() -> []i64 { var xs: [4]i64 = [1, 2, 3, 4]; let s: []i64 = xs; return s } fn main() { }",
        "E0334",
    );
    rejects_typecheck(
        "var G: []i64 = [] fn main() { var xs: [4]i64 = [1, 2, 3, 4]; G = xs; print_i64(len(G)) }",
        "E0334",
    );
    rejects_strict(
        "struct Holder { values: []i64 } fn main() { var xs: [4]i64 = [1, 2, 3, 4]; let h = Holder { values: xs }; print_i64(len(h.values)) }",
        "E0417",
    );
}

#[test]
fn rooted_pointer_slice_and_view_uses_remain_accepted() {
    accepts(
        "fn load(p: *i64) -> i64 { return *p } fn main() { var x: i64 = 7; let p: *i64 = (&mut x) as *i64; print_i64(load(p)) }",
    );
    accepts(
        "fn sum(values: []i64) -> i64 { var total: i64 = 0; var i: i64 = 0; while i < len(values) { total += values[i]; i += 1 } return total } fn main() { var xs: [3]i64 = [1, 2, 3]; let s: []i64 = xs; print_i64(sum(xs)); print_i64(sum(s)) }",
    );
    accepts(
        "struct Packet { kind: i64, size: i64 } view struct PacketView { kind: i64, size: i64 } fn main() { var packet = Packet { kind: 3, size: 9 }; let view: *PacketView = (&mut packet) as *PacketView; print_i64((*view).kind + (*view).size) }",
    );
}
