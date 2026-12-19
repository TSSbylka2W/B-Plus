use crate::{check_strict, check_strict_with_analysis};
use bpc_parser::load_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn codes(source: &str) -> Vec<String> {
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

const BUF: &str = "struct Buf<const N: i64> { data: [N]i64 }\n";

#[test]
fn symbolic_range_total_index_is_accepted_and_proven() {
    let source = format!(
        "{BUF}\
         #[total]\n\
         fn get<const N: i64>(buf: Buf<N>, idx: i64[0..N]) -> i64 {{\n\
             return buf.data[idx]\n\
         }}\n\
         fn main() {{\n\
             let b: Buf<4> = Buf::<4> {{ data: [10, 20, 30, 40] }};\n\
             print_i64(get::<4>(b, 2));\n\
         }}\n"
    );
    accepts(&source);
    let program = load_program(&source, "test.bplus").expect("load symbolic range");
    let resolution = resolve_program(&program, "test.bplus").expect("resolve symbolic range");
    let checked = check_program(&program, &resolution, "test.bplus").expect("typecheck range");
    let analysis = check_strict_with_analysis(&program, &resolution, &checked, "test.bplus")
        .expect("strict analysis");
    assert_eq!(
        analysis.proven_indices().len(),
        1,
        "expected one proven index for the specialized body: {:?}",
        analysis.proven_indices()
    );
}

#[test]
fn unproven_index_is_e0448_in_total_and_e0411_elsewhere() {
    rejects(
        "#[total] fn first(xs: [4]i64, idx: i64) -> i64 { return xs[idx] } fn main() { }",
        "E0448",
    );
    rejects(
        "fn first(xs: [4]i64, idx: i64) -> i64 { return xs[idx] } fn main() { }",
        "E0411",
    );
    accepts(
        "#[total] fn first(xs: [4]i64, idx: i64[0..4]) -> i64 { return xs[idx] } fn main() { }",
    );
}

#[test]
fn path_sensitive_narrowing_proves_plain_i64_indices() {
    accepts(
        "#[total] fn at(xs: [4]i64, idx: i64) -> i64 {\n\
             if idx >= 0 && idx < 4 { return xs[idx] }\n\
             return 0\n\
         }\n\
         fn main() { }",
    );
    accepts(
        "fn sum(xs: [4]i64) -> i64 {\n\
             var total: i64 = 0;\n\
             for i in 0..4 { total += xs[i] }\n\
             return total\n\
         }\n\
         fn main() { }",
    );
    accepts(&format!(
        "{BUF}\
         #[total] fn at<const N: i64>(xs: [N]i64, idx: i64) -> i64 {{\n\
             if idx >= 0 && idx < N {{ return xs[idx] }}\n\
             return 0\n\
         }}\n\
         fn sum<const N: i64>(xs: [N]i64) -> i64 {{\n\
             var total: i64 = 0;\n\
             for i in 0..N {{ total += xs[i] }}\n\
             return total\n\
         }}\n\
         fn main() {{\n\
             let xs: [4]i64 = [1, 2, 3, 4];\n\
             print_i64(at::<4>(xs, 2) + sum::<4>(xs));\n\
         }}\n"
    ));
}

#[test]
fn total_division_and_remainder_accept_nonzero_ranges() {
    accepts(
        "#[total] fn quot(a: i64[0..100], b: i64[1..100]) -> i64 {\n\
             return a / b\n\
         }\n\
         #[total] fn quot_neg(a: i64[0..100], b: i64[-50..-1]) -> i64 {\n\
             return a / b\n\
         }\n\
         #[total] fn rem(a: i64[0..100], b: i64[1..100]) -> i64 {\n\
             return a % b\n\
         }\n\
         #[total] fn rem_neg(a: i64[0..100], b: i64[-50..-1]) -> i64 {\n\
             return a % b\n\
         }\n\
         fn main() { }",
    );
}

#[test]
fn total_division_and_remainder_reject_unguarded_zero_with_e0449() {
    rejects(
        "#[total] fn quot(a: i64[0..100], b: i64) -> i64 { return a / b } fn main() { }",
        "E0449",
    );
    rejects(
        "#[total] fn rem(a: i64[0..100], b: i64) -> i64 { return a % b } fn main() { }",
        "E0449",
    );
    rejects(
        "#[total] fn scale(a: i64[0..100], b: i64) -> i64 {\n\
             var x: i64 = a;\n\
             x %= b;\n\
             return x\n\
         }\n\
         fn main() { }",
        "E0449",
    );
    rejects(
        "fn quot(a: i64, b: i64) -> i64 { return a / b } fn main() { }",
        "E0412",
    );
}
