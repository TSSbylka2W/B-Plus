use crate::ids::MirBlockId;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_fuzz_tests::execute;
use crate::opt_stage5_tests::{function, lower_raw};
use bpc_parser::ast::BinaryOp;

pub fn loop_nests(function: &MirFunction) -> usize {
    let count = function.blocks.len();
    let mut reach = vec![vec![false; count]; count];
    for (index, block) in function.blocks.iter().enumerate() {
        let mut mark = |target: MirBlockId| {
            if let Some(slot) = reach
                .get_mut(index)
                .and_then(|row| row.get_mut(target.index()))
            {
                *slot = true;
            }
        };
        match block.terminator.as_ref() {
            Some(MirTerminator::Goto(target)) => mark(*target),
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => {
                mark(*then_block);
                mark(*else_block);
            }
            _ => {}
        }
    }
    for pivot in 0..count {
        for source in 0..count {
            if reach[source][pivot] {
                for target in 0..count {
                    if reach[pivot][target] {
                        reach[source][target] = true;
                    }
                }
            }
        }
    }
    let mut assigned = vec![false; count];
    let mut nests = 0;
    for root in 0..count {
        if assigned[root] {
            continue;
        }
        let members: Vec<usize> = (0..count)
            .filter(|&other| reach[root][other] && reach[other][root])
            .collect();
        for &member in &members {
            assigned[member] = true;
        }
        if members.len() > 1 || reach[root][root] {
            nests += 1;
        }
    }
    nests
}

const FAT_LOOP: &str = "fn tile_work(n: i64) -> i64 {\n\
    var xs: [200]i64\n\
    for i in 0..200 { xs[i] = i * 3 }\n\
    var acc: i64 = 1\n\
    for j in 0..n {\n\
        acc = acc + xs[j] * 2 + j\n\
        xs[j] = acc - j\n\
    }\n\
    return acc + xs[0] + xs[199]\n\
    }\n\
    fn main() { print_i64(tile_work(10)) }\n";

fn has_tile_marker(function: &MirFunction) -> bool {
    function.blocks.iter().any(|block| {
        let subtracts = block.instrs.iter().any(|instr| {
            matches!(
                instr,
                MirInstr::Binary {
                    op: BinaryOp::Subtract,
                    ..
                }
            )
        });
        let combines = block.instrs.iter().any(|instr| {
            matches!(
                instr,
                MirInstr::Binary {
                    op: BinaryOp::LogicalAnd,
                    ..
                }
            )
        });
        subtracts && combines
    })
}

fn lower_optimized(source: &str) -> crate::MirProgram {
    let mut program = lower_raw(source);
    crate::optimize_program(&mut program);
    for function in &mut program.functions {
        if !function.secret {
            crate::opt_tiling::tile_loops(function);
        }
    }
    if let Err(error) = crate::verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    program
}

#[test]
fn default_optimizer_leaves_loops_untiled() {
    let original = lower_raw(FAT_LOOP);
    let mut optimized = lower_raw(FAT_LOOP);
    crate::optimize_program(&mut optimized);
    let before = function(&original, "tile_work");
    let after = function(&optimized, "tile_work");
    assert!(!has_tile_marker(after), "default optimizer tiled the loop");
    for input in [0, 1, 7, 63, 64, 65, 127, 128, 199, 200] {
        assert_eq!(execute(before, input), execute(after, input));
    }
}

#[test]
fn tiles_fat_counted_loop_and_preserves_results() {
    let original = lower_raw(FAT_LOOP);
    let optimized = lower_optimized(FAT_LOOP);
    let before = function(&original, "tile_work");
    let after = function(&optimized, "tile_work");
    assert!(has_tile_marker(after), "fat loop was not tiled");
    for input in [0, 1, 7, 63, 64, 65, 127, 128, 199, 200] {
        assert_eq!(
            execute(before, input),
            execute(after, input),
            "tiled loop differs for n={input}"
        );
    }
}

const BRANCH_LOOP: &str = "fn tile_branch(n: i64) -> i64 {\n\
    var xs: [200]i64\n\
    for i in 0..200 { xs[i] = i * 3 }\n\
    var acc: i64 = 1\n\
    for j in 0..n {\n\
        acc = acc + xs[j] * 2 + j\n\
        xs[j] = acc - j\n\
        if acc < 0 { return -1 }\n\
    }\n\
    return acc + xs[0] + xs[199]\n\
    }\n\
    fn main() { print_i64(tile_branch(10)) }\n";

#[test]
fn tiles_counted_loop_with_inner_branch() {
    let original = lower_raw(BRANCH_LOOP);
    let optimized = lower_optimized(BRANCH_LOOP);
    let before = function(&original, "tile_branch");
    let after = function(&optimized, "tile_branch");
    assert!(has_tile_marker(after), "branching loop was not tiled");
    for input in [0, 1, 7, 63, 64, 65, 127, 128, 199, 200] {
        assert_eq!(
            execute(before, input),
            execute(after, input),
            "tiled branching loop differs for n={input}"
        );
    }
}

const WHILE_CONST_BOUND: &str = "fn tile_while() -> i64 {\n\
    var xs: [100]i64\n\
    var acc: i64 = 3\n\
    var i: i64 = 0\n\
    while i < 100 {\n\
        xs[i] = acc + i\n\
        acc = xs[i] * 2 - i\n\
        if acc < 0 { acc = 0 }\n\
        i += 1\n\
    }\n\
    return acc + xs[99]\n\
    }\n\
    fn main() { print_i64(tile_while()) }\n";

#[test]
fn tiles_while_loop_with_header_constant_bound() {
    let original = lower_raw(WHILE_CONST_BOUND);
    let optimized = lower_optimized(WHILE_CONST_BOUND);
    let before = function(&original, "tile_while");
    let after = function(&optimized, "tile_while");
    assert!(has_tile_marker(after), "while loop was not tiled");
    assert_eq!(execute(before, 0), execute(after, 0));
}

#[test]
fn tiles_nested_guarded_matmul_loops() {
    let source = include_str!("../../../benchmarks/matmul.bplus");
    let optimized = lower_optimized(source);
    let main = function(&optimized, "main");
    assert!(has_tile_marker(main), "matmul loops were not tiled");
}

#[test]
fn leaves_lightweight_loop_untiled() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var acc: i64 = 0\n\
        for i in 0..n { acc = acc + i }\n\
        return acc\n\
        }\n\
        fn main() { print_i64(sum(10)) }\n";
    let optimized = lower_optimized(source);
    let after = function(&optimized, "sum");
    assert!(!has_tile_marker(after), "lightweight loop was tiled");
}
