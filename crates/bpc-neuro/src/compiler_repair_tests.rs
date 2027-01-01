use super::{diagnostic_kind, repair_with_diagnostics};
use crate::verify_pool_types::diagnostic_item;

#[test]
fn classifies_rust_and_oracle_diagnostics() {
    assert_eq!(
        diagnostic_kind("E0308", "mismatched types"),
        "type_mismatch"
    );
    assert_eq!(
        diagnostic_kind("E0382", "use of moved value"),
        "use_after_move"
    );
    assert_eq!(
        diagnostic_kind("E-ORACLE-TEST", "assertion failed"),
        "test_assertion"
    );
    assert_eq!(
        diagnostic_kind("E0412", "cannot find type `Widget` in this scope"),
        "unresolved_type"
    );
}

#[test]
fn classifies_quality_diagnostics() {
    assert_eq!(
        diagnostic_kind("E-QUALITY-ALLOC", "asm contains 2 heap allocation calls"),
        "quality_alloc"
    );
    assert_eq!(
        diagnostic_kind("E-QUALITY-PANIC", "asm contains 1 panic/bounds paths"),
        "quality_panic"
    );
    assert_eq!(
        diagnostic_kind("E-QUALITY-STACK", "asm stack frame 4096 exceeds limit 1024"),
        "quality_stack"
    );
    assert_eq!(
        diagnostic_kind("E-QUALITY-COMPILE", "optimized asm build failed"),
        "quality_compile"
    );
}

#[test]
fn replaces_unwrap_and_expect_in_quality_panic_repair() {
    let source = "pub fn pick(value: Option<i64>) -> i64 {\n    let first = value.unwrap();\n    first\n}\npub fn other(value: Option<i64>) -> i64 {\n    value.expect(\"missing\")\n}\n";
    let item = diagnostic_item(
        "E-QUALITY-PANIC",
        "asm contains 2 panic/bounds paths",
        0,
        1,
        false,
    );
    let fixed = repair_with_diagnostics(source, &[item]);
    assert_eq!(fixed.matches("unwrap_or_default").count(), 2, "{fixed}");
    assert!(!fixed.contains(".unwrap()"), "{fixed}");
    assert!(!fixed.contains(".expect("), "{fixed}");
}

#[test]
fn closes_unclosed_delimiters_for_syntax_repair() {
    let source = "pub fn broken(value: i64) -> i64 {\n    if value > 0 {\n        return value;\n";
    let item = diagnostic_item("E-DELIM", "unclosed bracket", 0, 1, true);
    let fixed = repair_with_diagnostics(source, &[item]);
    assert!(fixed.ends_with("}\n}\n"), "{fixed}");
}

#[test]
fn rewrites_str_addition_and_inserts_numeric_cast() {
    let source = "pub fn join(a: &str, b: &str) -> String {\n    return a + b;\n}\n";
    let start = u32::try_from(source.find("a + b").expect("offset")).expect("u32");
    let item = diagnostic_item(
        "E0369",
        "cannot add `&str` to `&str`",
        start,
        start + 1,
        false,
    );
    let fixed = repair_with_diagnostics(source, &[item]);
    assert!(fixed.contains("format!(\"{}{}\", a, b)"), "{fixed}");
    let cast = "pub fn len(a: &str) -> i64 {\n    return a.len();\n}\n";
    let start = u32::try_from(cast.find("a.len()").expect("offset")).expect("u32");
    let item = diagnostic_item(
        "E0308",
        "mismatched types: expected `i64`, found `usize`",
        start,
        start + 7,
        false,
    );
    let fixed = repair_with_diagnostics(cast, &[item]);
    assert!(fixed.contains("(a.len()) as i64"), "{fixed}");
}

#[test]
fn skips_cast_repair_inside_function_signature() {
    let source = "pub fn ring_push(slots: &mut [i64], capacity: i64) -> i64 {\n    if capacity <= 0 {\n        return 0;\n    }\n    capacity\n}\n";
    let start = u32::try_from(source.find(") -> i64").expect("paren")).expect("u32");
    let item = diagnostic_item(
        "E0308",
        "mismatched types: expected `i64`, found `usize`",
        start,
        start.saturating_add(1),
        false,
    );
    let fixed = repair_with_diagnostics(source, &[item]);
    assert_eq!(fixed, source);
    assert!(!fixed.contains(") as i64"));
    assert!(!fixed.contains("try_from"));
}

#[test]
fn rewrites_usize_try_from_and_u64_cast() {
    let source = "pub fn index(value: i64) -> usize {\n    return value;\n}\n";
    let start = u32::try_from(source.find("value;").unwrap_or(0)).unwrap_or(0);
    let item = diagnostic_item(
        "E0308",
        "mismatched types: expected `usize`, found `i64`",
        start,
        start.saturating_add(5),
        false,
    );
    let fixed = repair_with_diagnostics(source, &[item]);
    assert!(
        fixed.contains("usize::try_from(value).unwrap_or_default()"),
        "{fixed}"
    );
    let source = "pub fn widen(value: usize) -> u64 {\n    return value;\n}\n";
    let start = u32::try_from(source.find("value;").unwrap_or(0)).unwrap_or(0);
    let item = diagnostic_item(
        "E0308",
        "mismatched types: expected `u64`, found `usize`",
        start,
        start.saturating_add(5),
        false,
    );
    let fixed = repair_with_diagnostics(source, &[item]);
    assert!(fixed.contains("(value) as u64"), "{fixed}");
}

#[test]
fn synthesizes_rust_struct_and_bplus_global_declarations() {
    let rust = "pub fn read(frame: Frame) -> i64 {\n    frame.value\n}\n";
    let item = diagnostic_item(
        "E0412",
        "cannot find type `Frame` in this scope",
        0,
        1,
        false,
    );
    let fixed = repair_with_diagnostics(rust, &[item]);
    assert!(fixed.starts_with("pub struct Frame {"), "{fixed}");
    assert!(fixed.contains("pub value: i64"), "{fixed}");
    let bplus = "fn step() -> i64 {\n    return TOTAL\n}\n";
    let item = diagnostic_item(
        "E0425",
        "cannot find value `TOTAL` in this scope",
        0,
        1,
        false,
    );
    let fixed = repair_with_diagnostics(bplus, &[item]);
    assert!(fixed.starts_with("var TOTAL: i64 = 0\n"), "{fixed}");
}

#[test]
fn inserts_zero_divisor_guard_for_bplus_and_rust_modulo() {
    assert_eq!(
        diagnostic_kind("E0412", "divisor of `%` may be zero"),
        "zero_divisor"
    );
    let bplus = "fn mod_bucket_edge(value: i64, stride: i64) -> i64 {\n    let unit: i64 = stride & 255\n    let bucket: i64 = value % unit\n    return bucket\n}\n";
    let start = u32::try_from(bplus.find("value % unit").unwrap_or(0)).unwrap_or(0);
    let item = diagnostic_item(
        "E0412",
        "divisor of `%` may be zero",
        start,
        start.saturating_add(12),
        false,
    );
    let fixed = repair_with_diagnostics(bplus, &[item]);
    assert!(
        fixed.contains(
            "if unit == 0 {\n        return 0\n    }\n    let bucket: i64 = value % unit"
        ),
        "{fixed}"
    );
    let rust = "pub fn rem(value: i64, divisor: i64) -> i64 {\n    let raw = value % divisor;\n    raw\n}\n";
    let start = u32::try_from(rust.find("value % divisor").unwrap_or(0)).unwrap_or(0);
    let item = diagnostic_item(
        "E0449",
        "divisor of `%` may be zero in a total function",
        start,
        start.saturating_add(15),
        false,
    );
    let fixed = repair_with_diagnostics(rust, &[item]);
    assert!(
        fixed.contains(
            "if divisor == 0 {\n        return 0;\n    }\n    let raw = value % divisor;"
        ),
        "{fixed}"
    );
}

#[test]
fn synthesizes_struct_fields_from_literal_usage() {
    let rust = "pub fn make() -> Point {\n    Point { x: 1, label: \"ok\" }\n}\n";
    let item = diagnostic_item(
        "E0412",
        "cannot find type `Point` in this scope",
        0,
        1,
        false,
    );
    let fixed = repair_with_diagnostics(rust, &[item]);
    assert!(fixed.contains("pub x: i64,"), "{fixed}");
    assert!(fixed.contains("pub label: &'static str,"), "{fixed}");
}

#[test]
fn declares_missing_crate_root_types() {
    assert_eq!(
        diagnostic_kind("E0433", "cannot find `SpscRing` in the crate root"),
        "unresolved_type"
    );
    let item = diagnostic_item(
        "E0433",
        "cannot find `SpscRing` in the crate root",
        0,
        1,
        false,
    );
    let fixed = repair_with_diagnostics("pub fn solution() {\n}\n", &[item]);
    assert!(fixed.contains("pub struct SpscRing"), "{fixed}");
}

#[test]
fn repairs_slice_compare_and_result_tuple_return() {
    let source = "pub fn parse_packet<'a>(input: &'a [u8]) -> Result<(&'a [u8], usize), u8> {\n    match input {\n        _ if input == 0 => -1,\n        _ => 0\n    }\n}\n";
    let op_start = u32::try_from(source.find("==").unwrap_or(0)).unwrap_or(0);
    let cmp = diagnostic_item(
        "E0277",
        "can't compare `&[u8]` with `{integer}`",
        op_start,
        op_start.saturating_add(2),
        false,
    );
    let fixed = repair_with_diagnostics(source, &[cmp]);
    assert!(fixed.contains("input.is_empty()"), "{fixed}");
    let num = u32::try_from(fixed.find("-1").unwrap_or(0)).unwrap_or(0);
    let mismatch = diagnostic_item(
        "E0308",
        "mismatched types: expected `Result<(&[u8], usize), u8>`, found integer -1",
        num,
        num.saturating_add(2),
        false,
    );
    assert_eq!(
        diagnostic_kind("E0277", "can't compare `&[u8]` with `{integer}`"),
        "operator_trait"
    );
    let repaired = repair_with_diagnostics(&fixed, &[mismatch]);
    assert!(repaired.contains("Ok((input, 0))"), "{repaired}");
}
