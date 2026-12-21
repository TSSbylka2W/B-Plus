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
    if let Err(error) = crate::verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    program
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
