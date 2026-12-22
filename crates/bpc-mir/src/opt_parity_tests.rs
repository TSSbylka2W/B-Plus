use crate::ir::{MirFunction, MirInstr};
use crate::opt_stage5_tests::{function, lower_raw, optimized};
use bpc_parser::ast::BinaryOp;

fn binary_count(function: &MirFunction, wanted: BinaryOp) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Binary { op, .. } if *op == wanted))
        .count()
}

const PARITY: &str = "fn parity(x: i64) -> i64 {\n\
    var y: i64 = x\n\
    for i in 0..8 {\n\
        if y % 2 == 0 { y = y / 2 } else { y = y * 3 + 1 }\n\
    }\n\
    return y\n\
    }\n\
    fn main() { print_i64(parity(7)) }\n";

#[test]
fn rewrites_power_of_two_remainder_zero_test_to_mask() {
    let before = function(&lower_raw(PARITY), "parity").clone();
    let program = optimized(PARITY);
    let after = function(&program, "parity");
    assert_eq!(binary_count(after, BinaryOp::Remainder), 0);
    assert!(binary_count(after, BinaryOp::BitAnd) > 0);
    for input in [0_u64, 1, 2, 7, 27, u64::MAX, u64::MAX - 6] {
        let expected = crate::opt_fuzz_tests::execute(&before, input);
        let actual = crate::opt_fuzz_tests::execute(after, input);
        assert_eq!(actual, expected, "input {input}");
    }
}

#[test]
fn keeps_remainder_when_value_is_used_beyond_zero_test() {
    let source = "fn rem(x: i64) -> i64 { return (x % 2) + (x % 4) }\n\
        fn main() { print_i64(rem(7)) }\n";
    let program = optimized(source);
    let rem = function(&program, "rem");
    assert!(binary_count(rem, BinaryOp::Remainder) > 0);
}
