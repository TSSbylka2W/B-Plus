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

fn has_binary(function: &MirFunction, op: BinaryOp) -> bool {
    function.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::Binary { op: other, .. } if *other == op))
    })
}

#[test]
fn folds_shared_else_diamond_into_select() {
    let source = "fn pick(x: i64, y: i64) -> i64 {\n\
        var best: i64 = 1\n\
        if x > 0 && y > 0 { best = 2 }\n\
        return best\n\
        }\n\
        fn main() { print_i64(pick(1, 2)) }\n";
    let program = optimized(source);
    let pick = function(&program, "pick");
    assert_eq!(select_count(pick), 2);
    assert!(!has_branch(pick));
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
fn keeps_branch_on_byte_constant_compare() {
    let source = "fn pick(x: i64) -> i64 {\n\
        let b: u8 = x as u8\n\
        var out: i64 = 0\n\
        if b == 65 { out = 1 } else { out = 2 }\n\
        return out\n\
        }\n\
        fn main() { print_i64(pick(65)) }\n";
    let program = optimized(source);
    let pick = function(&program, "pick");
    assert_eq!(select_count(pick), 0);
    assert!(has_branch(pick));
}

#[test]
fn keeps_branch_on_nested_byte_constant_compare() {
    let source = "fn pick(x: i64) -> i64 {\n\
        let flag: bool = read_i64() != 0\n\
        var out: i64 = 0\n\
        if flag {\n\
            let b: u8 = x as u8\n\
            if b == 34 { out = 1 } else { out = 2 }\n\
        } else { out = 3 }\n\
        return out\n\
        }\n\
        fn main() { print_i64(pick(34)) }\n";
    let program = optimized(source);
    let pick = function(&program, "pick");
    assert_eq!(select_count(pick), 0);
    assert!(has_branch(pick));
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
fn folds_conditional_swap_into_selects() {
    let source = "fn swap(a: i64, b: i64, flag: bool) -> i64 {\n\
        var x: i64 = a\n\
        var y: i64 = b\n\
        if flag {\n\
            let t: i64 = x\n\
            x = y\n\
            y = t\n\
        }\n\
        return x * 100 + y\n\
        }\n\
        fn main() { print_i64(swap(3, 7, read_i64() != 0)) }\n";
    let program = optimized(source);
    let swap = function(&program, "swap");
    assert_eq!(select_count(swap), 2);
    assert!(!has_branch(swap));
}

#[test]
fn folds_multi_write_diamond_into_selects() {
    let source = "fn adjust(x: i64, flag: bool) -> i64 {\n\
        var a: i64 = x\n\
        var b: i64 = x + 1\n\
        if flag {\n\
            a = a + 2\n\
            b = b + 3\n\
            a = a * 2\n\
        } else {\n\
            a = a - 1\n\
        }\n\
        return a * 100 + b\n\
        }\n\
        fn main() { print_i64(adjust(read_i64(), true)) }\n";
    let program = optimized(source);
    let adjust = function(&program, "adjust");
    assert_eq!(select_count(adjust), 2);
    assert!(!has_branch(adjust));
}

#[test]
fn keeps_branch_with_long_pure_arms() {
    let source = "fn heavy(x: i64, flag: bool) -> i64 {\n\
        var a: i64 = x\n\
        if flag {\n\
            a = a + 1\n\
            a = a * 2\n\
            a = a + 3\n\
            a = a - 4\n\
            a = a * 5\n\
            a = a + 6\n\
            a = a - 7\n\
        } else {\n\
            a = a + 5\n\
        }\n\
        return a\n\
        }\n\
        fn main() { print_i64(heavy(1, true)) }\n";
    let program = optimized(source);
    let heavy = function(&program, "heavy");
    assert_eq!(select_count(heavy), 0);
    assert!(has_branch(heavy));
}

#[test]
fn keeps_branch_with_memory_side_effect() {
    let source = "fn store(p: &mut i64, flag: bool) {\n\
        if flag { *p = 5 } else { *p = 7 }\n\
        }\n\
        fn main() {\n\
        var x: i64 = 0\n\
        store(&mut x, read_i64() != 0)\n\
        print_i64(x)\n\
        }\n";
    let program = optimized(source);
    let store = function(&program, "store");
    assert_eq!(select_count(store), 0);
    assert!(has_branch(store));
}

#[test]
fn folds_diamond_with_constant_condition() {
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

#[test]
fn guarded_even_division_becomes_shift() {
    let source = "fn choose(x: i64) -> i64 {\n\
        var result: i64 = 3 * x + 1\n\
        if x % 2 == 0 { result = x / 2 }\n\
        return result\n\
        }\n\
        fn main() { print_i64(choose(4)) }\n";
    let program = optimized(source);
    let choose = function(&program, "choose");
    assert!(!has_binary(choose, BinaryOp::Divide));
    assert!(has_binary(choose, BinaryOp::ShiftRight));
}

#[test]
fn guarded_bitand_division_becomes_shift() {
    let source = "fn choose(x: i64) -> i64 {\n\
        var result: i64 = 0\n\
        if (x & 3) == 0 { result = x / 4 } else { result = x + 1 }\n\
        return result\n\
        }\n\
        fn main() { print_i64(choose(8)) }\n";
    let program = optimized(source);
    let choose = function(&program, "choose");
    assert!(!has_binary(choose, BinaryOp::Divide));
    assert!(has_binary(choose, BinaryOp::ShiftRight));
}

#[test]
fn guarded_division_with_larger_divisor_is_kept() {
    let source = "fn choose(x: i64) -> i64 {\n\
        var result: i64 = x + 1\n\
        if x % 2 == 0 { result = x / 4 }\n\
        return result\n\
        }\n\
        fn main() { print_i64(choose(8)) }\n";
    let program = optimized(source);
    let choose = function(&program, "choose");
    assert!(has_binary(choose, BinaryOp::Divide));
}

#[test]
fn unguarded_division_is_kept() {
    let source = "fn half(x: i64) -> i64 { return x / 2 }\n\
        fn main() { print_i64(half(9)) }\n";
    let program = optimized(source);
    let half = function(&program, "half");
    assert!(has_binary(half, BinaryOp::Divide));
}

fn binary_count(function: &MirFunction, op: BinaryOp) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Binary { op: other, .. } if *other == op))
        .count()
}

#[test]
fn reduces_product_remainder_when_product_cannot_overflow() {
    let source = "fn main() {\n\
        let n: i64 = 20000000\n\
        var i: i64 = 1\n\
        var sum: i64 = 0\n\
        while i <= n {\n\
            sum += (i * i) % 97\n\
            i += 1\n\
        }\n\
        print_i64(sum)\n\
        }\n";
    let program = optimized(source);
    let main = function(&program, "main");
    assert_eq!(binary_count(main, BinaryOp::Remainder), 2);
    assert!(has_binary(main, BinaryOp::Multiply));
}

#[test]
fn keeps_product_remainder_when_product_may_overflow() {
    let source = "fn main() {\n\
        let x: i64 = read_i64()\n\
        print_i64((x * x) % 97)\n\
        }\n";
    let program = optimized(source);
    let main = function(&program, "main");
    assert_eq!(binary_count(main, BinaryOp::Remainder), 1);
    assert!(has_binary(main, BinaryOp::Multiply));
}
