use crate::ir::{MirFunction, MirInstr, VectorSimdKind};
use crate::opt_stage5_tests::{function, optimized};

fn simd_kinds(function: &MirFunction) -> Vec<VectorSimdKind> {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter_map(|instr| match instr {
            MirInstr::VectorSimd { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect()
}

#[test]
fn tropical_vector_add_lowers_to_max() {
    let source = "#[algebra(tropical)]\n\
        fn vmax(a: i32x8, b: i32x8) -> i32x8 { return a + b }\n\
        fn main() {\n\
            let a: [8]i32 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
            let b: [8]i32 = [8, 7, 6, 5, 4, 3, 2, 1]\n\
            let r: [8]i32 = vmax(a as i32x8, b as i32x8) as [8]i32\n\
            print_i64(r[0] as i64)\n\
        }\n";
    let program = optimized(source);
    assert_eq!(
        simd_kinds(function(&program, "vmax")),
        vec![VectorSimdKind::Max]
    );
    assert!(
        function(&program, "vmax")
            .blocks
            .iter()
            .flat_map(|block| &block.instrs)
            .all(|instr| !matches!(
                instr,
                MirInstr::VectorBinary {
                    op: bpc_parser::ast::BinaryOp::Add,
                    ..
                }
            ))
    );
}

#[test]
fn galois_vector_add_and_sub_lower_to_galois_simd() {
    let source = "#[algebra(galois)]\n\
        fn gsub(a: u32x8, b: u32x8) -> u32x8 { return a - b }\n\
        fn main() {\n\
            let a: [8]u32 = [9, 9, 9, 9, 9, 9, 9, 9]\n\
            let b: [8]u32 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
            let r: [8]u32 = gsub(a as u32x8, b as u32x8) as [8]u32\n\
            print_i64(r[0] as i64)\n\
        }\n";
    let program = optimized(source);
    assert_eq!(
        simd_kinds(function(&program, "gsub")),
        vec![VectorSimdKind::GaloisSubtract]
    );
}

#[test]
fn plastic_byte_vector_subtract_lowers_to_saturating_simd() {
    let source = "#[plastic]\n\
        fn decay(p: BitPlane<256>, q: BitPlane<256>) -> BitPlane<256> { return p - q }\n\
        fn main() {\n\
            let raw: [32]u8 = [9; 32]\n\
            let p: BitPlane<256> = raw as BitPlane<256>\n\
            let q: BitPlane<256> = raw as BitPlane<256>\n\
            let r: [32]u8 = decay(p, q) as [32]u8\n\
            print_i64(r[0] as i64)\n\
        }\n";
    let program = optimized(source);
    assert_eq!(
        simd_kinds(function(&program, "decay")),
        vec![VectorSimdKind::SaturatingSubtract]
    );
}
