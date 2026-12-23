use crate::ir::{MirFunction, MirInstr, VectorSimdKind};
use crate::opt_experimental_support::{int_function, reg};
use crate::opt_stage5_tests::{function, optimized};
use crate::opt_telemetry::{reset_opt_report, take_opt_report};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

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

fn vector_binary_function(ty: Ty) -> MirFunction {
    int_function(
        2,
        vec![None, None],
        2,
        vec![MirInstr::VectorBinary {
            dest: reg(0),
            op: BinaryOp::Add,
            left: reg(0),
            right: reg(1),
            ty,
        }],
        reg(0),
    )
}

#[test]
fn simd_telemetry_counts_applied_rewrites() {
    let source = "#[algebra(tropical)]\n\
        fn vadd(a: i32x8, b: i32x8) -> i32x8 { return a + b }\n\
        fn main() {\n\
            let a: [8]i32 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
            let b: [8]i32 = [8, 7, 6, 5, 4, 3, 2, 1]\n\
            let r: [8]i32 = vadd(a as i32x8, b as i32x8) as [8]i32\n\
            print_i64(r[0] as i64)\n\
        }\n";
    let _program = optimized(source);
    let report = take_opt_report();
    let stats = report.passes.get("simd").cloned().unwrap_or_default();
    assert!(stats.runs >= 1, "simd runs {}", stats.runs);
    assert!(stats.applied >= 1, "simd applied {}", stats.applied);
}

#[test]
fn simd_telemetry_records_mode_and_unsupported_op_skips() {
    let normal = "fn addv(a: i32x4, b: i32x4) -> i32x4 { return a + b }\n\
        fn main() {\n\
            let a: [4]i32 = [1, 2, 3, 4]\n\
            let b: [4]i32 = [5, 6, 7, 8]\n\
            let r: [4]i32 = addv(a as i32x4, b as i32x4) as [4]i32\n\
            print_i64(r[0] as i64)\n\
        }\n";
    let _ = optimized(normal);
    let report = take_opt_report();
    let stats = report.passes.get("simd").cloned().unwrap_or_default();
    assert!(
        stats.skip_reasons.get("mode").copied().unwrap_or(0) >= 1,
        "mode skips {stats:?}"
    );
    let tropical = "#[algebra(tropical)]\n\
        fn vsub(a: i32x4, b: i32x4) -> i32x4 { return a - b }\n\
        fn main() {\n\
            let a: [4]i32 = [5, 6, 7, 8]\n\
            let b: [4]i32 = [1, 2, 3, 4]\n\
            let r: [4]i32 = vsub(a as i32x4, b as i32x4) as [4]i32\n\
            print_i64(r[0] as i64)\n\
        }\n";
    let _ = optimized(tropical);
    let report = take_opt_report();
    let stats = report.passes.get("simd").cloned().unwrap_or_default();
    assert!(
        stats
            .skip_reasons
            .get("unsupported_op")
            .copied()
            .unwrap_or(0)
            >= 1,
        "unsupported_op skips {stats:?}"
    );
}

#[test]
fn simd_telemetry_records_width_skip_for_bad_vector_width() {
    let ty = Ty::Vector {
        element: IntKind::U8.into(),
        lanes: 8,
    };
    let mut function = vector_binary_function(ty);
    reset_opt_report();
    assert!(!crate::opt_algebra_simd::lower_vector_simd(&mut function));
    let report = take_opt_report();
    let stats = report.passes.get("simd").cloned().unwrap_or_default();
    assert_eq!(stats.skipped, 1);
    assert_eq!(stats.skip_reasons.get("width").copied().unwrap_or(0), 1);
}
