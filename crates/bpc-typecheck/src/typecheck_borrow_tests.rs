use crate::typecheck_tests::{check, check_error_codes};

#[test]
fn allows_disjoint_field_and_element_borrows() {
    check(
        "struct Pair { left: i64 right: i64 } fn swap(a: &mut i64, b: &mut i64) { *a += 1; *b += 2; } fn main() { var pair: Pair = Pair { left: 1, right: 2 }; swap(&mut pair.left, &mut pair.right); print_i64(pair.left + pair.right); }",
    );
    check(
        "fn bump(a: &mut i64, b: &mut i64) { *a += 1; *b += 2; } fn main() { var xs: [2]i64 = [1, 2]; bump(&mut xs[0], &mut xs[1]); print_i64(xs[0] + xs[1]); }",
    );
    let same_field = check_error_codes(
        "struct Pair { left: i64 right: i64 } fn bump(a: &mut i64, b: &mut i64) { *a += 1; *b += 2; } fn main() { var pair: Pair = Pair { left: 1, right: 2 }; bump(&mut pair.left, &mut pair.left); }",
    );
    assert!(same_field.iter().any(|code| code == "E0333"));
    let overlapping = check_error_codes(
        "struct Pair { left: i64 right: i64 } fn bump(a: &mut Pair, b: &mut i64) { *b += 1; a.left = 2; } fn main() { var pair: Pair = Pair { left: 1, right: 2 }; bump(&mut pair, &mut pair.left); }",
    );
    assert!(overlapping.iter().any(|code| code == "E0333"));
    let same_element = check_error_codes(
        "fn bump(a: &mut i64, b: &mut i64) { *a += 1; *b += 2; } fn main() { var xs: [2]i64 = [1, 2]; bump(&mut xs[1], &mut xs[1]); }",
    );
    assert!(same_element.iter().any(|code| code == "E0333"));
}
