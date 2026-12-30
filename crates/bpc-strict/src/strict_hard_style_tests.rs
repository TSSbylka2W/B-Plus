use bpc_parser::load_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn hard_style_ids(source: &str) -> Vec<String> {
    let program = load_program(source, "test.bplus").expect("parse");
    let resolution = resolve_program(&program, "test.bplus").expect("resolve");
    let checked = check_program(&program, &resolution, "test.bplus").expect("type check");
    crate::check_hard_style(&program, &resolution, &checked, "test.bplus")
        .into_iter()
        .map(|diagnostic| diagnostic.id().to_owned())
        .collect()
}

fn source_ids(source: &str) -> Vec<String> {
    let program = load_program(source, "test.bplus").expect("parse");
    let resolution = resolve_program(&program, "test.bplus").expect("resolve");
    let checked = check_program(&program, &resolution, "test.bplus").expect("type check");
    crate::check_hard_style_with_source(&program, &resolution, &checked, "test.bplus", source)
        .into_iter()
        .map(|diagnostic| diagnostic.id().to_owned())
        .collect()
}

#[test]
fn checked_intrinsic_rule_reports_guards_and_division() {
    assert!(hard_style_ids(
        "fn checked_add(left: i64, right: i64) -> i64 { if left > 0 { return left + right } return left + right } fn main() { print_i64(checked_add(left: 1, right: 2)) }"
    )
    .iter()
    .any(|code| code == "E0559"));
    assert!(hard_style_ids(
        "fn saturating_mul(left: i64, right: i64) -> i64 { return left * right / 2 } fn main() { print_i64(saturating_mul(left: 2, right: 3)) }"
    )
    .iter()
    .any(|code| code == "E0559"));
    assert!(!hard_style_ids(
        "fn checked_add(left: i64, right: i64) -> i64 { return left + right } fn main() { print_i64(checked_add(left: 1, right: 2)) }"
    )
    .iter()
    .any(|code| code == "E0559"));
    assert!(!hard_style_ids(
        "fn combine(left: i64, right: i64) -> i64 { if left > 0 { return left + right } return left - right } fn main() { print_i64(combine(left: 1, right: 2)) }"
    )
    .iter()
    .any(|code| code == "E0559"));
}

#[test]
fn loop_tail_guard_rule_requires_residual_check() {
    let missing = "const MAX_STEPS: i64 = 16\nfn scan(length: i64) -> i64 { var index: i64 = 0; var steps: i64 = 0; while index < length && steps < MAX_STEPS { index += 1; steps += 1 } return index } fn main() { print_i64(scan(length: 4)) }";
    assert!(hard_style_ids(missing).iter().any(|code| code == "E0560"));
    let guarded = "const MAX_STEPS: i64 = 16\nfn scan(length: i64) -> i64 { var index: i64 = 0; var steps: i64 = 0; while index < length && steps < MAX_STEPS { index += 1; steps += 1 } if index < length { return -1 } return index } fn main() { print_i64(scan(length: 4)) }";
    assert!(!hard_style_ids(guarded).iter().any(|code| code == "E0560"));
}

#[test]
fn loop_invariant_rule_reports_invariant_branch_and_flag_call() {
    let branch = "fn scan(negative: bool, length: i64) -> i64 { var index: i64 = 0; var total: i64 = 0; while index < length { let digit: i64 = index; if negative { total -= digit } else { total += digit } index += 1 } return total } fn main() { print_i64(scan(negative: true, length: 4)) }";
    assert!(hard_style_ids(branch).iter().any(|code| code == "E0561"));
    let hoisted = "fn scan(negative: bool, length: i64) -> i64 { let sign: i64 = if negative { -1 } else { 1 }; var index: i64 = 0; var total: i64 = 0; while index < length { let digit: i64 = index; total += digit * sign; index += 1 } return total } fn main() { print_i64(scan(negative: true, length: 4)) }";
    assert!(!hard_style_ids(hoisted).iter().any(|code| code == "E0561"));
    let call = "fn signed_value(value: i64, negative: bool) -> i64 { if negative { return 0 - value } return value } fn scan(negative: bool, length: i64) -> i64 { var index: i64 = 0; var total: i64 = 0; while index < length { let digit: i64 = index; total += signed_value(value: digit, negative: negative); index += 1 } return total } fn main() { print_i64(scan(negative: true, length: 4)) }";
    assert!(hard_style_ids(call).iter().any(|code| code == "E0561"));
}

#[test]
fn whitespace_rule_reports_runs_and_blank_before_close() {
    assert!(
        source_ids("fn main() {\n    print(\"ok\")\n\n\n}\n")
            .iter()
            .any(|code| code == "E0562")
    );
    assert!(
        source_ids("fn main() {\n\n\n    print(\"ok\")\n}\n")
            .iter()
            .any(|code| code == "E0562")
    );
    assert!(
        source_ids("fn main() {\n    print(\"ok\")\n\n}\n")
            .iter()
            .any(|code| code == "E0562")
    );
    assert!(
        !source_ids("fn main() {\n    print(\"ok\")\n}\n")
            .iter()
            .any(|code| code == "E0562")
    );
    assert!(
        !source_ids("fn main() {\n    print(\"a\")\n\n    print(\"b\")\n}\n")
            .iter()
            .any(|code| code == "E0562")
    );
}
