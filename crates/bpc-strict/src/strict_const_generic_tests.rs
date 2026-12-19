use crate::check_strict;
use bpc_parser::load_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn accepts(source: &str) {
    let program = match load_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("load failed: {error:?}"),
    };
    let resolution = match resolve_program(&program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(&program, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("type check failed: {:?}", error.diagnostics()),
    };
    if let Err(error) = check_strict(&program, &resolution, &checked, "test.bplus") {
        panic!("strict failed: {:?}", error.diagnostics());
    }
}

#[test]
fn const_generics_accept_arrays_and_expressions() {
    accepts(
        "struct Buf<const N: i64> { data: [N]i64 } \
         fn count<const N: i64>() -> i64 { return N } \
         fn first<const N: i64>(xs: [N]i64) -> i64 { return xs[0] } \
         fn main() { \
             let b: Buf<4> = Buf::<4> { data: [10, 20, 30, 40] }; \
             print_i64(b.data[2] + count::<7>()); \
             let xs: [3]i64 = [5, 6, 7]; \
             print_i64(first::<3>(xs)); \
         }",
    );
}

#[test]
fn const_generics_accept_mixed_type_and_const_params() {
    accepts(
        "enum Boxed<T, const N: i64> { Full(T, [N]i64), Empty } \
         fn main() { \
             let x: Boxed<i64, 2> = Boxed::<i64, 2>.Full(9, [1, 2]); \
             match x { \
                 Boxed::<i64, 2>.Full(v, arr) => { print_i64(v + arr[1]) } \
                 Boxed::<i64, 2>.Empty => { print_i64(0) } \
             } \
         }",
    );
}

fn rejects_load(source: &str, needle: &str) {
    let Err(diagnostics) = load_program(source, "test.bplus") else {
        panic!("expected load failure containing `{needle}`");
    };
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id() == "E0001" && diagnostic.message().contains(needle)),
        "diagnostics: {diagnostics:?}"
    );
}

#[test]
fn const_generic_argument_kind_is_checked() {
    rejects_load(
        "struct Pair<T> { value: T } \
         fn main() { let p: Pair<4> = Pair::<4> { value: 1 }; print_i64(p.value) }",
        "requires a type argument",
    );
    rejects_load(
        "struct Buf<const N: i64> { data: [N]i64 } \
         fn main() { let b: Buf<i64> = Buf::<i64> { data: [1] }; print_i64(b.data[0]) }",
        "requires a non-negative integer",
    );
}

#[test]
fn unknown_const_parameter_in_array_length_is_rejected() {
    rejects_load(
        "fn use_len(xs: [N]i64) -> i64 { return 0 } \
         fn main() { print_i64(0) }",
        "unknown const parameter `N`",
    );
}
