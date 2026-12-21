use crate::ir::{MirFunction, MirInstr};
use bpc_parser::ast::{BinaryOp, UnaryOp};

const BITPLANE_SOURCE: &str = "fn main() {\n\
    let raw: [32]u8 = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32]\n\
    var p: BitPlane<256> = raw as BitPlane<256>\n\
    let ones: BitPlane<256> = p ^ ~p\n\
    let zero: BitPlane<256> = p & ~p\n\
    let flip: BitPlane<256> = p ^ ones\n\
    let back: BitPlane<256> = ~flip\n\
    let same: bool = back == p\n\
    let q: BitPlane<64> = 5 as BitPlane<64>\n\
    let r: BitPlane<64> = q ^ ~q\n\
    let out: [32]u8 = back as [32]u8\n\
    print_i64(out[0] as i64)\n\
    print_bool(same)\n\
    print_i64(r as i64)\n\
    let z: [32]u8 = zero as [32]u8\n\
    print_i64(z[0] as i64)\n\
    }\n";

fn bitwise_ops(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| {
            matches!(
                instr,
                MirInstr::Binary {
                    op: BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor,
                    ..
                } | MirInstr::Unary {
                    op: UnaryOp::BitNot,
                    ..
                }
            )
        })
        .count()
}

#[test]
fn bitplane_folding_reduces_bitwise_instructions() {
    let raw_program = crate::opt_stage5_tests::lower_raw(BITPLANE_SOURCE);
    let optimized_program = crate::opt_stage5_tests::optimized(BITPLANE_SOURCE);
    let raw_main = crate::opt_stage5_tests::function(&raw_program, "main");
    let optimized_main = crate::opt_stage5_tests::function(&optimized_program, "main");
    let before = bitwise_ops(raw_main);
    let after = bitwise_ops(optimized_main);
    assert!(before > 0, "raw bitplane source had no bitwise ops");
    assert!(
        after < before,
        "bitplane folding did not shrink bitwise ops"
    );
    let instr_before = raw_main
        .blocks
        .iter()
        .map(|block| block.instrs.len())
        .sum::<usize>();
    let instr_after = optimized_main
        .blocks
        .iter()
        .map(|block| block.instrs.len())
        .sum::<usize>();
    assert!(
        instr_after < instr_before,
        "bitplane folding grew instructions"
    );
}
