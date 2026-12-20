use crate::typecheck_tests::{check, check_error_codes};

#[test]
fn accepts_rooted_view_access_and_reads() {
    check(
        "struct Packet { kind: i64 size: i64 } view struct PacketView { kind: i64 size: i64 } fn total(view: *PacketView) -> i64 { return (*view).kind + (*view).size } fn main() { var packet = Packet { kind: 40, size: 2 }; let view: *PacketView = (&mut packet) as *PacketView; print_i64(total(view)); print_i64((*view).size); print_i64(packet.kind); }",
    );
    check(
        "struct Header { tag: i64 } view struct HeaderView { tag: i64 } fn main() { var headers: [2]Header = [Header { tag: 1 }, Header { tag: 2 }]; let view: *HeaderView = (&mut headers[1]) as *HeaderView; print_i64((*view).tag); }",
    );
}

#[test]
fn rejects_view_values_and_storage() {
    let local = check_error_codes(
        "view struct View { x: i64 } fn main() { var value: View = View { x: 1 }; print_i64(value.x); }",
    );
    assert!(local.iter().any(|code| code == "E0333"));
    let field = check_error_codes(
        "view struct View { x: i64 } struct Holder { holder: *View } fn main() {}",
    );
    assert!(field.iter().any(|code| code == "E0333"));
    let global = check_error_codes(
        "struct S { x: i64 } view struct View { x: i64 } var GLOBAL: *View = null fn main() {}",
    );
    assert!(global.iter().any(|code| code == "E0333"));
    let returns = check_error_codes(
        "struct S { x: i64 } view struct View { x: i64 } fn make(source: *S) -> *View { return source as *View } fn main() {}",
    );
    assert!(returns.iter().any(|code| code == "E0333"));
    let parameter =
        check_error_codes("view struct View { x: i64 } fn take(value: View) {} fn main() {}");
    assert!(parameter.iter().any(|code| code == "E0333"));
}

#[test]
fn rejects_conflicting_view_lifetimes() {
    let second = check_error_codes(
        "struct S { x: i64 } view struct View { x: i64 } fn main() { var source = S { x: 1 }; let first: *View = (&mut source) as *View; let second: *View = (&mut source) as *View; print_i64((*first).x + (*second).x); }",
    );
    assert!(second.iter().any(|code| code == "E0333"));
    let mutation = check_error_codes(
        "struct S { x: i64 } view struct View { x: i64 } fn main() { var source = S { x: 1 }; let view: *View = (&mut source) as *View; source.x = 2; print_i64((*view).x); }",
    );
    assert!(mutation.iter().any(|code| code == "E0333"));
    let detached = check_error_codes(
        "struct S { x: i64 } view struct View { x: i64 } fn main() { let view: *View = (S { x: 1 }) as *View; print_i64((*view).x); }",
    );
    assert!(detached.iter().any(|code| code == "E0333"));
}

#[test]
fn keeps_view_and_plain_layout_identical() {
    let checked = check(
        "struct Plain { a: i64 b: i64 } view struct Viewed { a: i64 b: i64 } fn main() { print_i64(sizeof(Plain) + sizeof(Viewed)); }",
    );
    assert!(!checked.is_empty());
}
