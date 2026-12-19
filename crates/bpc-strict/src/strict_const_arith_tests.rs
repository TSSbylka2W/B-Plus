use crate::{check_strict, check_strict_with_analysis};
use bpc_parser::load_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn load(
    source: &str,
) -> (
    bpc_parser::ast::Program,
    bpc_resolver::Resolution,
    bpc_typecheck::CheckedProgram,
) {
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
    (program, resolution, checked)
}

fn codes(source: &str) -> Vec<String> {
    let (program, resolution, checked) = load(source);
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

#[test]
fn shifted_range_bounds_prove_total_indices() {
    let source = "struct Buf<const N: i64> { data: [N + 1]i64 }\n\
        #[total]\n\
        fn last<const N: i64>(buf: Buf<N>) -> i64 {\n\
            return buf.data[N]\n\
        }\n\
        #[total]\n\
        fn tail<const N: i64>(xs: [N]i64, idx: i64[1..N]) -> i64 {\n\
            return xs[idx]\n\
        }\n\
        #[total]\n\
        fn inner<const N: i64>(xs: [N]i64, idx: i64[0..N - 1]) -> i64 {\n\
            return xs[idx]\n\
        }\n\
        fn main() {\n\
            let buf: Buf<4> = Buf::<4> { data: [10, 20, 30, 40, 50] };\n\
            let xs: [4]i64 = [1, 2, 3, 4];\n\
            print_i64(last::<4>(buf) + tail::<4>(xs, 2) + inner::<4>(xs, 1));\n\
        }\n";
    accepts(source);
    let (program, resolution, checked) = load(source);
    let analysis = check_strict_with_analysis(&program, &resolution, &checked, "test.bplus")
        .expect("strict analysis");
    assert_eq!(
        analysis.proven_indices().len(),
        3,
        "expected three proven indices: {:?}",
        analysis.proven_indices()
    );
}

#[test]
fn shifted_bounds_still_reject_unproven_total_access() {
    rejects(
        "#[total] fn bad<const N: i64>(buf: [N + 1]i64, idx: i64) -> i64 { return buf[idx] }\n\
         fn main() { let xs: [5]i64 = [1, 2, 3, 4, 5]; print_i64(bad::<4>(xs, 2)) }\n",
        "E0448",
    );
    rejects(
        "#[total]\n\
         fn bad<const N: i64>(xs: [N]i64, idx: i64[0..N + 1]) -> i64 { return xs[idx] }\n\
         fn main() { let xs: [4]i64 = [1, 2, 3, 4]; print_i64(bad::<4>(xs, 2)) }\n",
        "E0448",
    );
}

#[test]
fn shifted_nonzero_range_is_safe_divisor_in_total_function() {
    accepts(
        "#[total]\n\
         fn ratio<const N: i64>(a: i64[0..100], b: i64[1..N - 1]) -> i64 { return a / b }\n\
         fn main() { print_i64(ratio::<8>(40, 6)) }\n",
    );
    rejects(
        "#[total]\n\
         fn ratio<const N: i64>(a: i64[0..100], b: i64[0..N - 1]) -> i64 { return a / b }\n\
         fn main() { print_i64(ratio::<8>(40, 6)) }\n",
        "E0449",
    );
}
