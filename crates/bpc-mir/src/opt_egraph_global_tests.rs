use crate::ids::MirBlockId;
use crate::ir::{MirBlock, MirInstr, MirTerminator};
use crate::opt_egraph::reduce_egraph;
use crate::opt_experimental_support::{binary, constant, int_function, reg};
use crate::opt_stage5_tests::{function, lower_raw, optimized};
use bpc_parser::ast::BinaryOp;

#[test]
fn global_egraph_rewrites_multiply_by_power_of_two_to_shift() {
    let mut function = int_function(
        1,
        vec![None],
        4,
        vec![constant(2, 8), binary(3, BinaryOp::Multiply, 0, 2)],
        reg(3),
    );
    reduce_egraph(&mut function);
    let instrs = &function.blocks[0].instrs;
    assert!(
        instrs.iter().any(|instr| matches!(
            instr,
            MirInstr::Binary {
                dest,
                op: BinaryOp::ShiftLeft,
                left,
                ..
            } if *dest == reg(3) && *left == reg(0)
        )),
        "expected shift left, got {instrs:?}"
    );
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn global_egraph_reduces_instructions_across_blocks() {
    let mut function = int_function(
        1,
        vec![None],
        5,
        vec![
            binary(2, BinaryOp::BitAnd, 0, 0),
            binary(3, BinaryOp::Add, 2, 0),
        ],
        reg(3),
    );
    let next = MirBlockId::new(1);
    function.blocks[0].terminator = Some(MirTerminator::Goto(next));
    function.blocks.push(MirBlock {
        instrs: vec![constant(4, 50), binary(4, BinaryOp::Multiply, 3, 4)],
        terminator: Some(MirTerminator::Return(Some(reg(4)))),
    });
    reduce_egraph(&mut function);
    let count: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    assert!(count < 4, "expected cross-block reduction, got {count}");
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn global_egraph_leaves_oversized_function_untouched() {
    let mut instrs = Vec::new();
    for index in 0..2600_usize {
        let left = if index == 0 { reg(0) } else { reg(index) };
        instrs.push(binary(index + 1, BinaryOp::Add, left.index(), 0));
    }
    let mut function = int_function(1, vec![None], 2602, instrs.clone(), reg(2600));
    let before = function.blocks[0].instrs.clone();
    reduce_egraph(&mut function);
    assert_eq!(function.blocks[0].instrs, before);
    assert_eq!(function.blocks[0].instrs.len(), instrs.len());
}

#[test]
fn global_egraph_preserves_loop_results() {
    let source = "fn mix(x: i64) -> i64 {\n\
        var a: i64 = x\n\
        for i in 0..5 {\n\
            a = (a + 1) * 4 + 3\n\
            a = (a - 2) * 8 - 1\n\
        }\n\
        return a\n\
        }\n\
        fn main() { print_i64(mix(5)) }\n";
    let raw = lower_raw(source);
    let before = function(&raw, "mix").clone();
    let program = optimized(source);
    let after = function(&program, "mix");
    for input in [0_u64, 1, 3, 17, u64::MAX] {
        assert_eq!(
            crate::opt_fuzz_tests::execute(after, input),
            crate::opt_fuzz_tests::execute(&before, input),
            "input {input}"
        );
    }
}

#[test]
fn egraph_records_applied_and_skip_telemetry() {
    let mut function = int_function(
        1,
        vec![None],
        4,
        vec![constant(2, 8), binary(3, BinaryOp::Multiply, 0, 2)],
        reg(3),
    );
    crate::opt_telemetry::reset_opt_report();
    reduce_egraph(&mut function);
    let report = crate::opt_telemetry::take_opt_report();
    let stats = report.passes.get("egraph").cloned().unwrap_or_default();
    assert_eq!(stats.runs, 1);
    assert!(stats.applied >= 1);
    let mut plain = int_function(1, vec![None], 2, vec![constant(1, 7)], reg(1));
    crate::opt_telemetry::reset_opt_report();
    crate::opt_egraph::reduce_egraph_light(&mut plain);
    let report = crate::opt_telemetry::take_opt_report();
    let stats = report.passes.get("egraph").cloned().unwrap_or_default();
    assert_eq!(stats.runs, 1);
    assert_eq!(stats.skipped, 1);
    assert_eq!(stats.skip_reasons.get("no_match"), Some(&1));
}
