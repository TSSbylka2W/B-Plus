use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_select_scan::speculatable;
use crate::opt_stage5_tests::{function, optimized};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

fn select_count(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Select { .. }))
        .count()
}

fn has_branch(function: &MirFunction) -> bool {
    function
        .blocks
        .iter()
        .any(|block| matches!(block.terminator, Some(MirTerminator::Branch { .. })))
}

#[test]
fn folds_diamond_into_select() {
    let source = "fn pick(x: i64) -> i64 {\n\
        var result: i64 = 0\n\
        if x > 0 { result = x + 1 } else { result = x - 1 }\n\
        return result\n\
        }\n\
        fn main() { print_i64(pick(1)) }\n";
    let program = optimized(source);
    let pick = function(&program, "pick");
    assert_eq!(select_count(pick), 1);
    assert!(!has_branch(pick));
}

#[test]
fn folds_nested_when_into_selects() {
    let source = "fn pick(x: i64) -> i64 {\n\
        return when { x < 0 => 0 - x, x == 0 => 7, _ => x + 1 }\n\
        }\n\
        fn main() { print_i64(pick(0)) }\n";
    let program = optimized(source);
    let pick = function(&program, "pick");
    assert_eq!(select_count(pick), 2);
    assert!(!has_branch(pick));
}

#[test]
fn folds_branch_without_else_assignment() {
    let source = "fn bump(x: i64) -> i64 {\n\
        var y: i64 = 10\n\
        if x > 0 { y = y + x }\n\
        return y\n\
        }\n\
        fn main() { print_i64(bump(5)) }\n";
    let program = optimized(source);
    let bump = function(&program, "bump");
    assert_eq!(select_count(bump), 1);
    assert!(!has_branch(bump));
}

#[test]
fn keeps_branch_with_runtime_division() {
    let source = "fn guarded(x: i64) -> i64 {\n\
        var y: i64 = 1\n\
        if x != 0 { y = 100 / x } else { y = 2 }\n\
        return y\n\
        }\n\
        fn main() { print_i64(guarded(4)) }\n";
    let program = optimized(source);
    let guarded = function(&program, "guarded");
    assert_eq!(select_count(guarded), 0);
    assert!(has_branch(guarded));
}

#[test]
fn folds_select_with_constant_condition() {
    let source = "fn main() { let x: i64 = when { 1 == 1 => 5, _ => 7 } print_i64(x) }\n";
    let program = optimized(source);
    let main = function(&program, "main");
    assert_eq!(select_count(main), 0);
    assert!(!has_branch(main));
}

#[test]
fn division_is_speculatable_only_for_safe_constants() {
    let left = MirVReg::new(0);
    let right = MirVReg::new(1);
    let binary = |op: BinaryOp| MirInstr::Binary {
        dest: MirVReg::new(2),
        op,
        left,
        right,
    };
    let mut consts = HashMap::new();
    assert!(!speculatable(&binary(BinaryOp::Divide), &consts));
    consts.insert(right, 0);
    assert!(!speculatable(&binary(BinaryOp::Divide), &consts));
    assert!(!speculatable(&binary(BinaryOp::Remainder), &consts));
    consts.insert(right, u64::MAX);
    assert!(!speculatable(&binary(BinaryOp::Divide), &consts));
    assert!(!speculatable(&binary(BinaryOp::Remainder), &consts));
    consts.insert(right, 2);
    assert!(speculatable(&binary(BinaryOp::Divide), &consts));
    assert!(speculatable(&binary(BinaryOp::Remainder), &consts));
}
