use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_stage5_tests::{function, optimized};

fn has_memcopy(function: &MirFunction, bytes: u64) -> bool {
    function.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::MemCopy { bytes: size, .. } if *size == bytes))
    })
}

#[test]
fn lowers_constant_byte_copy_loop_to_memcopy() {
    let source = "fn copy_bytes(dst: *u8, src: *u8) {\n\
        var j: i64 = 0\n\
        while j < 32 {\n\
            dst[j] = src[j]\n\
            j += 1\n\
        }\n\
    }\n\
    fn main() { print_i64(0) }\n";
    let program = optimized(source);
    let copy = function(&program, "copy_bytes");
    assert!(has_memcopy(copy, 32));
    assert!(
        !copy
            .blocks
            .iter()
            .any(|block| matches!(block.terminator, Some(MirTerminator::Branch { .. })))
    );
}

#[test]
fn keeps_strided_copy_loop() {
    let source = "fn copy_stride(dst: *u8, src: *u8) {\n\
        var j: i64 = 0\n\
        while j < 32 {\n\
            dst[j] = src[j]\n\
            j += 2\n\
        }\n\
    }\n\
    fn main() { print_i64(0) }\n";
    let program = optimized(source);
    let copy = function(&program, "copy_stride");
    assert!(!has_memcopy(copy, 32));
    assert!(copy.blocks.len() > 1);
}

#[test]
fn keeps_copy_loop_when_index_used_after_loop() {
    let source = "fn copy_used(dst: *u8, src: *u8) -> i64 {\n\
        var j: i64 = 0\n\
        while j < 32 {\n\
            dst[j] = src[j]\n\
            j += 1\n\
        }\n\
        return j\n\
    }\n\
    fn main() { print_i64(0) }\n";
    let program = optimized(source);
    let copy = function(&program, "copy_used");
    assert!(!has_memcopy(copy, 32));
}
