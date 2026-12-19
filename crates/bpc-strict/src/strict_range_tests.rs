use crate::check_strict;
use bpc_parser::ast::TypeExpr;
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

fn parser_codes(source: &str) -> Vec<String> {
    match bpc_parser::parse_program(source, "test.bplus") {
        Ok(_) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    }
}

#[test]
fn parser_accepts_static_range_types() {
    for text in [
        "i64[0..100]",
        "i8[-128..0]",
        "u16[0..65536]",
        "i64[0x10..0b10001]",
        "i64[0o10..20]",
    ] {
        let ty = TypeExpr::parse_text(text);
        assert!(
            matches!(ty, Some(TypeExpr::Range { .. })),
            "expected range for `{text}`, got {ty:?}"
        );
    }
    let source = r"
fn bounded(x: i64[0..100], y: i8[-128..0]) -> i64[0..100] {
    let z: i64[0..100] = x;
    return z
}
fn main() { }
";
    assert_eq!(parser_codes(source).len(), 0);
}

#[test]
fn parser_rejects_invalid_static_ranges_with_e0444() {
    for annotation in [
        "bool[0..1]",
        "i64[10..10]",
        "i64[10..5]",
        "i64[0..9223372036854775809]",
        "u8[-1..2]",
        "i64[0..]",
        "string[0..4]",
    ] {
        let source = format!("fn f(x: {annotation}) {{ }} fn main() {{ }}");
        let found = parser_codes(&source);
        assert!(
            found.iter().any(|code| code == "E0444"),
            "expected E0444 for `{annotation}`, got {found:?}"
        );
    }
}

#[test]
fn ranges_erase_to_base_integers_in_typecheck() {
    accepts(
        r"
fn small() -> i64[0..10] { return 3 }
fn main() {
    let wide: i64 = small();
    let narrow: i64[0..10] = small();
    let sum: i64 = wide + narrow;
    print_i64(sum)
}
",
    );
}

#[test]
fn strict_accepts_checked_range_flow_and_indexing() {
    accepts(
        r"
fn inc(x: i64[0..10]) -> i64[0..11] {
    return x + 1
}
fn guarded(n: i64) -> i64[0..10] {
    if n < 0 { return 0 }
    if n >= 10 { return 0 }
    return n
}
fn main() {
    let xs: [4]i64 = [10, 20, 30, 40];
    let index: i64[0..4] = 2;
    let a: i64[0..10] = 5;
    let b: i64[0..11] = inc(a);
    let c: i64[0..10] = guarded(-5);
    print_i64(xs[index] + b + c)
}
",
    );
}

#[test]
fn strict_accepts_total_arithmetic_with_static_ranges() {
    accepts(
        r"
total trait Math {
    fn add(x: i64[0..100], y: i64[0..100]) -> i64[0..200];
}
impl Math for i64 {
    fn add(x: i64[0..100], y: i64[0..100]) -> i64[0..200] {
        let sum: i64[0..200] = x + y;
        return sum + 0
    }
}
#[total]
fn inc(x: i64[0..100]) -> i64[0..101] {
    return x + 1
}
fn main() {
    print_i64(Math.add(3, 4))
    print_i64(inc(8))
}
",
    );
}

#[test]
fn strict_rejects_values_outside_static_range_with_e0445() {
    rejects(
        "fn f() { let x: i64[0..10] = 10; print_i64(x) } fn main() { }",
        "E0445",
    );
    rejects(
        "fn f(n: i64) { let x: i64[0..10] = n; print_i64(x) } fn main() { }",
        "E0445",
    );
    rejects(
        "fn f(n: i64) -> i64[0..10] { return n } fn main() { }",
        "E0445",
    );
    rejects(
        "fn g(x: i64[0..10]) { print_i64(x) } fn main() { g(10) }",
        "E0445",
    );
    rejects(
        "fn main() { var x: i64[0..10] = 0; x = -1; print_i64(x) }",
        "E0445",
    );
    rejects(
        "fn main() { var x: i64[0..10] = 9; x += 1; print_i64(x) }",
        "E0445",
    );
    rejects(
        "fn source() -> i64 { return 5 } \
         fn main() { let x: i64[0..10] = source(); print_i64(x) }",
        "E0445",
    );
}

#[test]
fn strict_rejects_total_overflow_with_e0446() {
    rejects(
        "total trait Math { fn inc(x: i64) -> i64; } \
         impl Math for i64 { fn inc(x: i64) -> i64 { return x + 1 } } \
         fn main() { }",
        "E0446",
    );
    rejects(
        "total trait Math { fn neg(x: i64) -> i64; } \
         impl Math for i64 { fn neg(x: i64) -> i64 { return -x } } \
         fn main() { }",
        "E0446",
    );
    rejects(
        "total trait Math { fn bump(x: i64) -> i64; } \
         impl Math for i64 { \
             fn bump(x: i64) -> i64 { \
                 var value: i64 = x; value += 1; return value \
             } \
         } \
         fn main() { }",
        "E0446",
    );
}

#[test]
fn total_functions_only_call_total_functions() {
    accepts(
        r"
#[total]
fn helper(x: i64[0..10]) -> i64[0..20] {
    return x + 1
}
total trait Walk {
    fn walk(x: i64[0..10]) -> i64[0..20];
}
impl Walk for i64 {
    fn walk(x: i64[0..10]) -> i64[0..20] {
        return helper(x)
    }
}
fn main() { print_i64(Walk.walk(3)) }
",
    );
    rejects(
        r"
fn helper(x: i64[0..10]) -> i64[0..20] {
    return x + 1
}
total trait Walk {
    fn walk(x: i64[0..10]) -> i64[0..20];
}
impl Walk for i64 {
    fn walk(x: i64[0..10]) -> i64[0..20] {
        return helper(x)
    }
}
fn main() { }
",
        "E0447",
    );
}
