use crate::ir::{MirFunction, MirInstr};
use crate::opt_stage5_tests::{function, optimized};
use bpc_parser::ast::BinaryOp;

fn optimized_function(source: &str, name: &str) -> MirFunction {
    let program = optimized(source);
    function(&program, name).clone()
}

fn count_loads(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Load { .. } | MirInstr::LoadBe { .. }))
        .count()
}

fn count_binary(function: &MirFunction, op: BinaryOp) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Binary { op: other, .. } if *other == op))
        .count()
}

#[test]
fn splits_memory_reduction_loop_into_lanes() {
    let source = "fn work(n: i64[0..9]) -> i64 {\n\
        var a: [8]i64 = [3, 1, 4, 1, 5, 9, 2, 6]\n\
        var s: i64 = 0\n\
        var i: i64 = 0\n\
        while i < n {\n\
            s += a[i] * 3\n\
            i += 1\n\
        }\n\
        return s\n\
        }\n\
        fn main() { print_i64(work(8)) }\n";
    let function = optimized_function(source, "work");
    assert!(count_loads(&function) >= 5);
    assert!(function.blocks.len() >= 7);
}

#[test]
fn keeps_memory_map_loop_for_llvm_vectorizer() {
    let source = "fn fill(n: i64[0..9]) -> i64 {\n\
        var a: [8]i64 = [0, 0, 0, 0, 0, 0, 0, 0]\n\
        var i: i64 = 0\n\
        while i < n {\n\
            a[i] = i * 3 + 1\n\
            i += 1\n\
        }\n\
        return a[7]\n\
        }\n\
        fn main() { print_i64(fill(8)) }\n";
    let function = optimized_function(source, "fill");
    assert!(function.blocks.len() < 7);
}

#[test]
fn keeps_pure_arithmetic_loop_unrolled_only_by_backend() {
    let source = "fn calc(n: i64) -> i64 {\n\
        var s: i64 = 0\n\
        var i: i64 = 0\n\
        while i < n {\n\
            let m: i64 = i & 255\n\
            s += (m * m) % 97\n\
            i += 1\n\
        }\n\
        return s\n\
        }\n\
        fn main() { print_i64(calc(1000)) }\n";
    let function = optimized_function(source, "calc");
    assert!(count_binary(&function, BinaryOp::Remainder) < 4);
    assert!(function.blocks.len() < 12);
}
