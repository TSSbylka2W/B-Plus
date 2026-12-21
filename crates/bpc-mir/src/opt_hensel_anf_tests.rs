use crate::ir::{MirFunction, MirInstr};
use crate::opt_polyhedral_eval_tests::run_function;
use crate::opt_stage5_tests::{function, lower_raw, optimized};
use bpc_parser::ast::{BinaryOp, UnaryOp};

const HENSEL_SOURCE: &str = "fn work(x: u64) -> u64 {\n\
    let a: u64 = x / 3\n\
    let b: u64 = x % 7\n\
    let c: u64 = (x + 17 as u64) / 13\n\
    let d: u64 = (x ^ 99 as u64) % 25\n\
    return a ^ b ^ c ^ d\n\
    }\n\
    fn main() { print_i64(work(5 as u64) as i64) }\n";

const ANF_SOURCE: &str = "fn work(a: i64) -> i64 {\n\
    let b: i64 = a ^ 12345\n\
    let diff: i64 = (a | b) & ~(a & b)\n\
    let zero: i64 = a & ~a\n\
    let left: i64 = (a | b) & ~b\n\
    return diff ^ zero ^ left\n\
    }\n\
    fn main() { print_i64(work(42)) }\n";

fn count_op(function: &MirFunction, op: BinaryOp) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| matches!(instr, MirInstr::Binary { op: other, .. } if *other == op))
        .count()
}

fn count_not(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| {
            matches!(
                instr,
                MirInstr::Unary {
                    op: UnaryOp::BitNot,
                    ..
                }
            )
        })
        .count()
}

fn count_divrem(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| {
            matches!(
                instr,
                MirInstr::Binary {
                    op: BinaryOp::Divide | BinaryOp::Remainder,
                    ..
                }
            )
        })
        .count()
}

#[test]
fn hensel_rewrites_odd_constant_divisions() {
    let raw_program = lower_raw(HENSEL_SOURCE);
    let optimized_program = optimized(HENSEL_SOURCE);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    assert!(count_divrem(raw) >= 4, "raw source lacked divisions");
    assert_eq!(count_divrem(after), 0, "hensel left integer division");
    let inputs = [
        0_u64,
        1,
        2,
        3,
        7,
        13,
        12345,
        1_u64 << 63,
        (1_u64 << 63) + 1_234_567_890_123_456_789,
        u64::MAX,
        u64::MAX - 1,
    ];
    for input in inputs {
        let signed = i64::from_ne_bytes(input.to_ne_bytes());
        let div_three = signed.wrapping_div(3);
        let rem_seven = signed.wrapping_rem(7);
        let div_thirteen = signed.wrapping_add(17).wrapping_div(13);
        let rem_twenty_five = (signed ^ 0x63).wrapping_rem(25);
        let value = div_three ^ rem_seven ^ div_thirteen ^ rem_twenty_five;
        let expected = u64::from_ne_bytes(value.to_ne_bytes());
        assert_eq!(
            run_function(after, input),
            Some((expected, 0)),
            "input {input}"
        );
    }
}

#[test]
fn anf_reduces_bitwise_expression_without_changing_value() {
    let raw_program = lower_raw(ANF_SOURCE);
    let optimized_program = optimized(ANF_SOURCE);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    let raw_ops = count_op(raw, BinaryOp::BitAnd)
        + count_op(raw, BinaryOp::BitOr)
        + count_op(raw, BinaryOp::BitXor)
        + count_not(raw);
    let after_ops = count_op(after, BinaryOp::BitAnd)
        + count_op(after, BinaryOp::BitOr)
        + count_op(after, BinaryOp::BitXor)
        + count_not(after);
    assert!(raw_ops > 0, "raw source lacked bitwise ops");
    assert!(after_ops < raw_ops, "anf did not shrink bitwise chain");
    assert_eq!(count_not(after), 0, "anf left unary bitwise not");
    let inputs = [
        0_u64,
        1,
        42,
        0x55AA,
        0x0FF0,
        u64::MAX,
        u64::from_ne_bytes((-1_i64).to_ne_bytes()),
    ];
    for input in inputs {
        let expected = run_function(raw, input);
        assert!(expected.is_some(), "raw evaluator failed for {input}");
        assert_eq!(run_function(after, input), expected, "input {input}");
    }
}
