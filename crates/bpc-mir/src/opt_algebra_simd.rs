use crate::ir::{MirFunction, MirInstr, VectorSimdKind};
use crate::opt_telemetry::{record_applied, record_run, record_skip};
use bpc_hir::AlgebraMode;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn valid_width(ty: &Ty) -> bool {
    matches!(ty.vector_bytes(), Some(16 | 32))
}

fn simd_kind(mode: AlgebraMode, plastic: bool, op: BinaryOp, ty: &Ty) -> Option<VectorSimdKind> {
    if !valid_width(ty) {
        return None;
    }
    let (kind, _) = ty.vector_int_parts()?;
    match mode {
        AlgebraMode::Tropical if kind.size() == 4 && op == BinaryOp::Add => {
            Some(VectorSimdKind::Max)
        }
        AlgebraMode::Galois if kind.size() == 4 && op == BinaryOp::Add => {
            Some(VectorSimdKind::GaloisAdd)
        }
        AlgebraMode::Galois if kind.size() == 4 && op == BinaryOp::Subtract => {
            Some(VectorSimdKind::GaloisSubtract)
        }
        AlgebraMode::None if plastic && kind == IntKind::U8 && op == BinaryOp::Add => {
            Some(VectorSimdKind::SaturatingAdd)
        }
        AlgebraMode::None if plastic && kind == IntKind::U8 && op == BinaryOp::Subtract => {
            Some(VectorSimdKind::SaturatingSubtract)
        }
        _ => None,
    }
}

fn tropical_mul(mode: AlgebraMode, op: BinaryOp, ty: &Ty) -> bool {
    ty.vector_int_parts()
        .is_some_and(|(kind, _)| kind.size() == 4)
        && mode == AlgebraMode::Tropical
        && op == BinaryOp::Multiply
}

fn skip_reason(mode: AlgebraMode, plastic: bool, ty: &Ty) -> &'static str {
    if !valid_width(ty) {
        return "width";
    }
    let Some((kind, _)) = ty.vector_int_parts() else {
        return "mode";
    };
    let lane_ok = match mode {
        AlgebraMode::None => plastic && kind == IntKind::U8,
        AlgebraMode::Tropical | AlgebraMode::Galois => kind.size() == 4,
    };
    if lane_ok { "unsupported_op" } else { "mode" }
}

pub fn lower_vector_simd(function: &mut MirFunction) -> bool {
    record_run("simd");
    let mode = function.algebra;
    let plastic = function.neuro_flags.saturating();
    let mut changed = false;
    for block in &mut function.blocks {
        for instr in &mut block.instrs {
            let MirInstr::VectorBinary {
                dest,
                op,
                left,
                right,
                ty,
            } = instr
            else {
                continue;
            };
            if let Some(kind) = simd_kind(mode, plastic, *op, ty) {
                *instr = MirInstr::VectorSimd {
                    dest: *dest,
                    kind,
                    left: *left,
                    right: *right,
                    ty: ty.clone(),
                };
                changed = true;
                record_applied("simd", 1);
                continue;
            }
            if tropical_mul(mode, *op, ty) {
                *op = BinaryOp::Add;
                changed = true;
                record_applied("simd", 1);
                continue;
            }
            record_skip("simd", skip_reason(mode, plastic, ty));
        }
    }
    changed
}
