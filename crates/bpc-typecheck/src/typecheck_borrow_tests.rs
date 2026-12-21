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

#[test]
fn rejects_slice_and_mutable_argument_overlap_in_one_call() {
    let mutate = check_error_codes(
        "fn touch(xs: []i64, slot: &mut i64) { *slot += xs[0]; } fn main() { var xs: [2]i64 = [1, 2]; touch(xs, &mut xs[0]); }",
    );
    assert!(mutate.iter().any(|code| code == "E0333"));
    let reverse = check_error_codes(
        "fn touch(xs: []i64, slot: &mut i64) { *slot += xs[0]; } fn main() { var xs: [2]i64 = [1, 2]; touch(xs, &mut xs[1]); }",
    );
    assert!(reverse.iter().any(|code| code == "E0333"));
    let bound = check_error_codes(
        "fn touch(xs: []i64, slot: &mut i64) { *slot += xs[0]; } fn main() { var xs: [2]i64 = [1, 2]; let view: []i64 = xs; touch(view, &mut xs[0]); }",
    );
    assert!(bound.iter().any(|code| code == "E0333"));
    check(
        "fn touch(xs: []i64, slot: &mut i64) { *slot += xs[0]; } fn main() { var xs: [2]i64 = [1, 2]; var other: i64 = 3; touch(xs, &mut other); }",
    );
    check(
        "fn pair(a: []i64, b: []i64) -> i64 { return a[0] + b[0]; } fn main() { var xs: [2]i64 = [1, 2]; print_i64(pair(xs, xs)); }",
    );
}

#[test]
fn bounded_slice_arguments_are_checked_statically() {
    check(
        "fn first(data: Bytes<4..8>) -> i64 { return data[0] as i64 } fn main() { var xs: [4]u8 = [1, 2, 3, 4]; print_i64(first(xs)); }",
    );
    let too_short = check_error_codes(
        "fn first(data: Bytes<4..8>) -> i64 { return data[0] as i64 } fn main() { var xs: [3]u8 = [1, 2, 3]; print_i64(first(xs)); }",
    );
    assert!(too_short.iter().any(|code| code == "E0323"));
    let too_long = check_error_codes(
        "fn first(data: Bytes<4..8>) -> i64 { return data[0] as i64 } fn main() { var xs: [9]u8 = [1, 2, 3, 4, 5, 6, 7, 8, 9]; print_i64(first(xs)); }",
    );
    assert!(too_long.iter().any(|code| code == "E0323"));
    let dynamic = check_error_codes(
        "fn first(data: Bytes<4..>) -> i64 { return data[0] as i64 } fn other(xs: []u8) -> i64 { return first(xs) } fn main() { }",
    );
    assert!(dynamic.iter().any(|code| code == "E0323"));
    let indirect = check_error_codes(
        "fn first(data: Bytes<4..>) -> i64 { return data[0] as i64 } fn main() { let f = first; }",
    );
    assert!(indirect.iter().any(|code| code == "E0323"));
}
