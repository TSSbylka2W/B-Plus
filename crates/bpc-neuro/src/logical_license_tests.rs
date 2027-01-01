use super::{LicenseState, zero_illegal};

#[test]
fn tracks_active_scopes_and_expired_locals() {
    let state = LicenseState::from_signature("pub fn f(a: i64) -> i64");
    let active_prefix = "pub fn f(a: i64) -> i64 {\n    let inner: i64 = 1;\n";
    assert!(state.permits(active_prefix, "inner"));
    assert!(state.permits(active_prefix, "a"));
    let closed_prefix = "pub fn f(a: i64) -> i64 {\n    {\n        let inner: i64 = 1;\n    }\n";
    assert!(!state.permits(closed_prefix, "inner"));
    assert!(state.permits(closed_prefix, "{"));
}

#[test]
fn masks_illegal_lifetimes_and_return_types() {
    let state = LicenseState::from_signature("pub fn scan<'a>(data: &'a [u8], n: i64) -> i64");
    assert!(state.permits("pub fn scan<'a>(data: &'a [u8], n: i64) -> i64 {", "'a"));
    assert!(!state.permits("pub fn scan<'a>(data: &'a [u8], n: i64) -> i64 {", "'b"));
    let return_prefix = "pub fn scan<'a>(data: &'a [u8], n: i64) -> i64 {\n    return ";
    assert!(!state.permits(return_prefix, "data"));
    assert!(state.permits(return_prefix, "n"));
    let mut logits = [7_i64, 9, 11];
    let masked = zero_illegal(
        &state,
        return_prefix,
        &[(0, "data"), (1, "n"), (2, "'b")],
        &mut logits,
    );
    assert_eq!(masked, 2);
    assert_eq!(logits, [0, 9, 0]);
}
