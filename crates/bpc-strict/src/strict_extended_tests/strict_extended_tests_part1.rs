use super::*;
#[test]
pub fn hygiene_names_reject_placeholders_e0541() {
    assert!(hard_style_has(
        "fn helper() -> i64 { return 1 } fn main() { }",
        "E0541"
    ));
    assert!(hard_style_has(
        "fn process(tmp: i64) -> i64 { return tmp } fn main() { print_i64(process(1)) }",
        "E0541"
    ));
    assert!(!hard_style_has(
        "fn score(value: i64) -> i64 { return value } fn main() { print_i64(score(1)) }",
        "E0541"
    ));
}

#[test]
pub fn local_constants_require_two_uses_e0542() {
    assert!(hard_style_has(
        "fn main() { const LIMIT_ITEMS: i64 = 4; print_i64(LIMIT_ITEMS) }",
        "E0542"
    ));
    assert!(!hard_style_has(
        "fn main() { const LIMIT_ITEMS: i64 = 4; print_i64(LIMIT_ITEMS + LIMIT_ITEMS) }",
        "E0542"
    ));
}

#[test]
pub fn fake_parameter_use_reports_e0543() {
    assert!(hard_style_has(
        "fn compute(value: i64) -> i64 { let _ = value; return 1 } fn main() { print_i64(compute(2)) }",
        "E0543"
    ));
    assert!(hard_style_has(
        "fn compute(value: i64) -> i64 { return value + 0 } fn main() { print_i64(compute(2)) }",
        "E0543"
    ));
}

#[test]
pub fn function_length_limit_reports_e0544() {
    let mut body = String::from("fn main() {\n");
    for index in 0..52 {
        let _ = writeln!(body, "let value{index}: i64 = 1; print_i64(value{index})");
    }
    body.push('}');
    assert!(hard_style_has(&body, "E0544"));
}

#[test]
pub fn unbounded_loop_reports_e0545() {
    assert!(hard_style_has(
        "fn main() { loop { print_i64(1) } }",
        "E0545"
    ));
    assert!(hard_style_has(
        "fn main() { var flag: bool = true; while flag { flag = false } }",
        "E0545"
    ));
    assert!(!hard_style_has(
        "const MAX_STEPS: i64 = 10; fn main() { var steps: i64 = 0; while steps < MAX_STEPS { steps += 1; print_i64(steps) } }",
        "E0545"
    ));
}

#[test]
pub fn magic_string_literal_in_logic_reports_e0546() {
    assert!(!hard_style_has(
        "const EXPECTED: string = \"ready\"; fn main() { let line: string = read_line(); if line == EXPECTED { print(line) } }",
        "E0546"
    ));
    assert!(hard_style_has(
        "fn main() { let line: string = read_line(); if line == \"ready\" { print(line) } }",
        "E0546"
    ));
}

#[test]
pub fn boolean_parameter_trap_reports_e0547() {
    assert!(hard_style_has(
        "fn check(flag: bool, count: i64) -> i64 { if flag { return count } return 0 } fn main() { print_i64(check(flag: true, count: 2)) }",
        "E0547"
    ));
    assert!(!hard_style_has(
        "fn check(flag: bool) -> i64 { if flag { return 1 } return 0 } fn main() { print_i64(check(flag: true)) }",
        "E0547"
    ));
}

#[test]
pub fn loop_allocation_reports_e0548() {
    assert!(hard_style_has(
        "#[init_alloc] fn build() { for index in 0..4 { let bytes: i64 = mem_alloc(8); if bytes == 0 { return } let freed: i64 = mem_free(bytes); if freed < 0 { return } } } fn main() { build() }",
        "E0548"
    ));
}

#[test]
pub fn silent_error_fallback_reports_e0549() {
    assert!(hard_style_has(
        "fn decode(status_code: i64) -> i64 { if status_code < 0 { return 0 } return status_code } fn main() { print_i64(decode(1)) }",
        "E0549"
    ));
    assert!(!hard_style_has(
        "fn decode(status_code: i64) -> i64 { if status_code < 0 { return status_code } return status_code } fn main() { print_i64(decode(1)) }",
        "E0549"
    ));
}

#[test]
pub fn parameter_bloat_reports_e0550() {
    assert!(hard_style_has(
        "fn sum(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64) -> i64 { return a + b + c + d + e + f } fn main() { print_i64(sum(a: 1, b: 2, c: 3, d: 4, e: 5, f: 6)) }",
        "E0550"
    ));
}

#[test]
pub fn nested_loop_reports_e0551() {
    assert!(hard_style_has(
        "fn main() { for row in 0..4 { for column in 0..4 { print_i64(row + column) } } }",
        "E0551"
    ));
    assert!(!hard_style_has(
        "#[matrix_kernel] fn main() { for row in 0..4 { for column in 0..4 { print_i64(row + column) } } }",
        "E0551"
    ));
}

#[test]
pub fn ambiguous_unit_constant_reports_e0552() {
    assert!(hard_style_has(
        "const NETWORK_TIMEOUT: i64 = 100; fn main() { print_i64(NETWORK_TIMEOUT) }",
        "E0552"
    ));
    assert!(!hard_style_has(
        "const NETWORK_TIMEOUT_MS: i64 = 100; fn main() { print_i64(NETWORK_TIMEOUT_MS) }",
        "E0552"
    ));
}

#[test]
pub fn unproven_division_reports_e0553() {
    assert!(hard_style_has(
        "fn divide(total: i64, parts: i64) -> i64 { return total / parts } fn main() { print_i64(divide(total: 8, parts: 2)) }",
        "E0553"
    ));
    assert!(!hard_style_has(
        "fn divide(total: i64, parts: i64) -> i64 { if parts == 0 { return 0 } return total / parts } fn main() { print_i64(divide(total: 8, parts: 2)) }",
        "E0553"
    ));
}

#[test]
pub fn trivial_test_input_reports_e0554() {
    assert!(hard_style_has(
        "test \"tiny\" { let values: [2]i64 = [1, 2]; assert(values[0] == 1) } fn main() { }",
        "E0554"
    ));
    assert!(hard_style_has(
        "test \"sorted\" { let values: [4]i64 = [1, 2, 3, 4]; assert(values[0] == 1) } fn main() { }",
        "E0554"
    ));
    assert!(!hard_style_has(
        "test \"varied\" { let values: [4]i64 = [4, 1, 3, 2]; assert(values[0] == 4) } fn main() { }",
        "E0554"
    ));
}

#[test]
pub fn manual_buffer_offset_reports_e0555() {
    assert!(hard_style_has(
        "fn main() { let base: i64 = 0; let at: i64 = 1; let byte: i64 = mem_read_u8(base, at + 2); print_i64(byte) }",
        "E0555"
    ));
    assert!(!hard_style_has(
        "fn main() { var index: i64 = 0; index += 1; let byte: i64 = mem_read_u8(0, index); print_i64(byte) }",
        "E0555"
    ));
}

#[test]
pub fn overflow_prone_bounds_check_reports_e0556() {
    assert!(hard_style_has(
        "fn fits(position: i64, length: i64, capacity: i64) -> bool { return position + length > capacity } fn main() { print_i64(1) }",
        "E0556"
    ));
    assert!(!hard_style_has(
        "fn fits(position: i64, length: i64, capacity: i64) -> bool { return capacity - position >= length } fn main() { print_i64(1) }",
        "E0556"
    ));
}

#[test]
pub fn unchecked_write_without_guard_reports_e0557() {
    assert!(hard_style_has(
        "fn writer_write_unchecked(addr: i64, value: i64) { } fn main() { writer_write_unchecked(0, 1) }",
        "E0557"
    ));
    assert!(!hard_style_has(
        "fn writer_ensure(count: i64) { } fn writer_write_unchecked(addr: i64, value: i64) { } fn main() { writer_ensure(2); writer_write_unchecked(0, 1) }",
        "E0557"
    ));
}

#[test]
pub fn identical_branch_reports_e0558() {
    assert!(hard_style_has(
        "fn pick(value: i64) -> i64 { if value > 0 { return value } else { return value } } fn main() { print_i64(pick(2)) }",
        "E0558"
    ));
    assert!(hard_style_has(
        "fn pick(value: i64) -> i64 { if value > 0 { return 7 } return 7 } fn main() { print_i64(pick(2)) }",
        "E0558"
    ));
    assert!(!hard_style_has(
        "fn pick(value: i64) -> i64 { if value > 0 { return 1 } return 2 } fn main() { print_i64(pick(2)) }",
        "E0558"
    ));
}
