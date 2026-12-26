use crate::ir::{MirFunction, MirInstr};
use crate::opt_granlund::{DivisionPlan, reduce_granlund};
use crate::opt_polyhedral_eval_tests::run_function;
use crate::opt_stage5_tests::{function, lower_raw, optimized};
use bpc_parser::ast::BinaryOp;

const SIGNED_SOURCE: &str = "fn sdiv(x: i64) -> i64 {\n\
    let a: i64 = x / 2\n\
    let b: i64 = x / 3\n\
    let c: i64 = x / 7\n\
    let d: i64 = x / 10\n\
    let e: i64 = x / 1000\n\
    let f: i64 = x / 1000000\n\
    return a ^ b ^ c ^ d ^ e ^ f\n\
    }\n\
    fn srem(x: i64) -> i64 {\n\
    let a: i64 = x % 2\n\
    let b: i64 = x % 3\n\
    let c: i64 = x % 7\n\
    let d: i64 = x % 10\n\
    let e: i64 = x % 1000\n\
    let f: i64 = x % 1000000\n\
    return a ^ b ^ c ^ d ^ e ^ f\n\
    }\n\
    fn main() { print_i64(sdiv(123456789)) print_i64(srem(123456789)) }\n";

const UNSIGNED_SOURCE: &str = "fn udiv(x: u64) -> u64 {\n\
    let a: u64 = x / 2\n\
    let b: u64 = x / 3\n\
    let c: u64 = x / 7\n\
    let d: u64 = x / 10\n\
    let e: u64 = x / 1000\n\
    let f: u64 = x / 1000000\n\
    let g: u64 = x / 9223372036854775808\n\
    let h: u64 = x / 9223372036854775809\n\
    let i: u64 = x / 18446744073709551615\n\
    return a ^ b ^ c ^ d ^ e ^ f ^ g ^ h ^ i\n\
    }\n\
    fn urem(x: u64) -> u64 {\n\
    let a: u64 = x % 2\n\
    let b: u64 = x % 3\n\
    let c: u64 = x % 7\n\
    let d: u64 = x % 10\n\
    let e: u64 = x % 1000\n\
    let f: u64 = x % 1000000\n\
    let g: u64 = x % 9223372036854775808\n\
    let h: u64 = x % 9223372036854775809\n\
    let i: u64 = x % 18446744073709551615\n\
    return a ^ b ^ c ^ d ^ e ^ f ^ g ^ h ^ i\n\
    }\n\
    fn main() { print_i64(udiv(123456789) as i64) print_i64(urem(123456789) as i64) }\n";

const MILLION_SOURCE: &str = "fn calc(x: i64) -> i64 {\n\
    let q: i64 = x / 1000000\n\
    let r: i64 = x % 1000000\n\
    return q ^ r\n\
    }\n\
    fn main() { print_i64(calc(123456789)) }\n";

const UNTOUCHED_SOURCE: &str = "fn by_one(x: i64) -> i64 { return x / 1 }\n\
    fn rem_one(x: i64) -> i64 { return x % 1 }\n\
    fn by_zero(x: i64) -> i64 { let z: i64 = 0 return x / z }\n\
    fn by_negative(x: i64) -> i64 { return x / -3 }\n\
    fn dynamic(x: i64, y: i64) -> i64 { return x / y }\n\
    fn main() { print_i64(by_one(5)) print_i64(rem_one(5)) }\n";

const SIGNED_DIVISORS: [i64; 6] = [2, 3, 7, 10, 1_000, 1_000_000];
const UNSIGNED_DIVISORS: [u64; 9] = [
    2,
    3,
    7,
    10,
    1_000,
    1_000_000,
    9_223_372_036_854_775_808,
    9_223_372_036_854_775_809,
    u64::MAX,
];

fn optimized_full(source: &str) -> crate::ir::MirProgram {
    let mut program = lower_raw(source);
    crate::optimize_program_with_granlund(&mut program);
    if let Err(error) = crate::verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    program
}

fn assert_no_divrem(function: &MirFunction) {
    assert_eq!(binary_count(function, BinaryOp::Divide), 0);
    assert_eq!(binary_count(function, BinaryOp::Remainder), 0);
}

fn binary_count(function: &MirFunction, op: BinaryOp) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Binary { op: other, .. } if *other == op))
        .count()
}

fn signed_expected(x: i64) -> (i64, i64) {
    let mut div = 0_i64;
    let mut rem = 0_i64;
    for divisor in SIGNED_DIVISORS {
        div ^= x.wrapping_div(divisor);
        rem ^= x.wrapping_rem(divisor);
    }
    (div, rem)
}

fn unsigned_expected(x: u64) -> (u64, u64) {
    let mut div = 0_u64;
    let mut rem = 0_u64;
    for divisor in UNSIGNED_DIVISORS {
        div ^= x / divisor;
        rem ^= x % divisor;
    }
    (div, rem)
}

#[test]
fn plans_select_power_magic_high_and_invalid() {
    assert_eq!(crate::plan_division(0), None);
    assert_eq!(crate::plan_division(1), None);
    assert_eq!(
        crate::plan_division(2),
        Some(DivisionPlan::Power { shift: 1 })
    );
    let pow1024 = Some(DivisionPlan::Power { shift: 10 });
    assert_eq!(crate::plan_division(1024), pow1024);
    let Some(DivisionPlan::Magic { magic, shift }) = crate::plan_division(7) else {
        panic!("seven must use magic");
    };
    assert_eq!(shift, 2);
    assert_eq!(magic, 2_635_249_153_387_078_803);
    assert!(matches!(
        crate::plan_division(10),
        Some(DivisionPlan::Magic { shift: 3, .. })
    ));
    assert_eq!(
        crate::plan_division(9_223_372_036_854_775_809),
        Some(DivisionPlan::High {
            divisor: 9_223_372_036_854_775_809
        })
    );
    assert_eq!(
        crate::plan_division(u64::MAX),
        Some(DivisionPlan::High { divisor: u64::MAX })
    );
}

#[test]
fn signed_granlund_matches_reference_across_divisors() {
    let program = optimized_full(SIGNED_SOURCE);
    let div = function(&program, "sdiv");
    let rem = function(&program, "srem");
    assert_no_divrem(div);
    assert_no_divrem(rem);
    let values = [
        0_i64,
        1,
        -1,
        123_456_789,
        -123_456_789,
        i64::MAX,
        i64::MIN,
        i64::MIN + 1,
    ];
    for x in values {
        let (expected_div, expected_rem) = signed_expected(x);
        assert_eq!(
            run_function(div, x.cast_unsigned()),
            Some((expected_div.cast_unsigned(), 0)),
            "sdiv({x})"
        );
        assert_eq!(
            run_function(rem, x.cast_unsigned()),
            Some((expected_rem.cast_unsigned(), 0)),
            "srem({x})"
        );
    }
}

#[test]
fn signed_division_by_million_matches_required_values() {
    let program = optimized_full(MILLION_SOURCE);
    let calc = function(&program, "calc");
    assert_no_divrem(calc);
    let values = [
        0_i64,
        1,
        999_999,
        1_000_000,
        1_000_001,
        123_456_789,
        i64::MAX,
        -1,
        -999_999,
        -1_000_000,
        -1_000_001,
        -123_456_789,
        i64::MIN,
    ];
    for x in values {
        let expected = x.wrapping_div(1_000_000) ^ x.wrapping_rem(1_000_000);
        assert_eq!(
            run_function(calc, x.cast_unsigned()),
            Some((expected.cast_unsigned(), 0)),
            "calc({x})"
        );
    }
}

#[test]
fn unsigned_granlund_matches_reference_across_divisors() {
    let program = optimized(UNSIGNED_SOURCE);
    let div = function(&program, "udiv");
    let rem = function(&program, "urem");
    assert_no_divrem(div);
    assert_no_divrem(rem);
    let values = [
        0_u64,
        1,
        1_000,
        999_999,
        1_000_000,
        1_000_001,
        123_456_789,
        18_111_410_295_998_405_999,
        9_223_372_036_854_775_807,
        9_223_372_036_854_775_808,
        9_223_372_036_854_775_809,
        u64::MAX,
    ];
    for x in values {
        let (expected_div, expected_rem) = unsigned_expected(x);
        assert_eq!(run_function(div, x), Some((expected_div, 0)), "udiv({x})");
        assert_eq!(run_function(rem, x), Some((expected_rem, 0)), "urem({x})");
    }
}

#[test]
fn granlund_leaves_one_zero_negative_and_dynamic_divisors() {
    let mut program = lower_raw(UNTOUCHED_SOURCE);
    for function in &mut program.functions {
        assert!(!reduce_granlund(function), "{}", function.name);
    }
    if let Err(error) = crate::verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    let by_one = function(&program, "by_one");
    let rem_one = function(&program, "rem_one");
    let by_zero = function(&program, "by_zero");
    let by_negative = function(&program, "by_negative");
    let dynamic = function(&program, "dynamic");
    assert_eq!(binary_count(by_one, BinaryOp::Divide), 1);
    assert_eq!(binary_count(rem_one, BinaryOp::Remainder), 1);
    assert_eq!(binary_count(by_zero, BinaryOp::Divide), 1);
    assert_eq!(binary_count(by_negative, BinaryOp::Divide), 1);
    assert_eq!(binary_count(dynamic, BinaryOp::Divide), 1);
}

#[test]
fn granlund_pass_directly_rewrites_signed_and_unsigned() {
    let source = "fn signed_calc(x: i64) -> i64 { return x / 1000000 }\n\
        fn unsigned_calc(x: u64) -> u64 { return x / 7 }\n\
        fn main() { print_i64(signed_calc(123456789)) }\n";
    let mut program = lower_raw(source);
    let signed = program
        .functions
        .iter_mut()
        .find(|item| item.name == "signed_calc");
    let Some(signed) = signed else {
        panic!("missing signed_calc");
    };
    assert!(
        reduce_granlund(signed),
        "signed rewrite failed: {signed:#?}"
    );
    let unsigned = program
        .functions
        .iter_mut()
        .find(|item| item.name == "unsigned_calc");
    assert!(unsigned.is_some_and(reduce_granlund));
    if let Err(error) = crate::verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    let signed = function(&program, "signed_calc");
    let unsigned = function(&program, "unsigned_calc");
    assert_no_divrem(signed);
    assert_no_divrem(unsigned);
    assert_eq!(
        run_function(signed, 123_456_789_u64),
        Some((123_i64.cast_unsigned(), 0))
    );
    assert_eq!(run_function(unsigned, u64::MAX), Some((u64::MAX / 7, 0)));
}
