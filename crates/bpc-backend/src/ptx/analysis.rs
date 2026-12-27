use crate::ptx::types::vreg_ty;
use bpc_mir::{MirFunction, MirInstr};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ElementwiseKind {
    Copy,
    Add,
    Sub,
    Mul,
    BiasRelu,
    SiluLoss,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KernelKind {
    Matmul,
    Elementwise(ElementwiseKind),
    Bitplane,
    QuantDot,
    MegaFusion,
    AdamW,
    Generic,
}

fn is_legacy_fixture(function: &MirFunction, name: &str) -> bool {
    let pinned = matches!(
        name,
        "gemm_tiled"
            | "bitplane_popc"
            | "quant_dot"
            | "fused_linear_silu_layernorm"
            | "adamw_step"
    );
    if !pinned || function.blocks.len() > 1 {
        return false;
    }
    function.blocks.iter().all(|block| {
        block.instrs.iter().all(|instr| {
            !matches!(
                instr,
                MirInstr::Call { .. }
                    | MirInstr::VectorBinary { .. }
                    | MirInstr::VectorUnary { .. }
                    | MirInstr::VectorCompare { .. }
                    | MirInstr::VectorSimd { .. }
                    | MirInstr::Opaque { .. }
            )
        }) && matches!(
            block.terminator,
            None | Some(bpc_mir::MirTerminator::Return(_))
        )
    })
}

pub(crate) fn classify(function: &MirFunction) -> KernelKind {
    let name = function.name.to_ascii_lowercase();
    if !is_legacy_fixture(function, &name) {
        return KernelKind::Generic;
    }
    if name.contains("adamw") {
        return KernelKind::AdamW;
    }
    if is_mega_fusion(&name) {
        return KernelKind::MegaFusion;
    }
    if is_bitplane(function, &name) {
        return KernelKind::Bitplane;
    }
    if is_quant_dot(function) {
        return KernelKind::QuantDot;
    }
    if is_matmul(function) {
        return KernelKind::Matmul;
    }
    if let Some(kind) = elementwise_kind(function) {
        return KernelKind::Elementwise(kind);
    }
    KernelKind::Generic
}

fn is_pointer_to(ty: &Ty, predicate: impl Fn(&Ty) -> bool) -> bool {
    matches!(ty, Ty::Ptr(inner) if predicate(inner))
}

fn is_f32(ty: &Ty) -> bool {
    matches!(ty, Ty::F32)
}

fn is_i64(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(IntKind::I64))
}

fn is_i8(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(IntKind::I8 | IntKind::U8))
}

fn is_i32(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(IntKind::I32 | IntKind::U32))
}

fn param_types(function: &MirFunction) -> Vec<Ty> {
    function.params.iter().map(|param| vreg_ty(function, *param)).collect()
}

fn is_mega_fusion(name: &str) -> bool {
    name.contains("mega_fus")
        || name.contains("fused_linear")
        || (name.contains("linear")
            && (name.contains("silu")
                || name.contains("gelu")
                || name.contains("layernorm")
                || name.contains("rmsnorm")
                || name.contains("layer_norm")
                || name.contains("rms_norm")))
}

fn is_bitplane(function: &MirFunction, name: &str) -> bool {
    let hint = name.contains("bitplane") || name.contains("bit_plane") || name.contains("popcount");
    if hint && function.params.len() >= 3 {
        return true;
    }
    function.blocks.iter().any(|block| {
        block.instrs.iter().any(|instr| {
            matches!(instr, MirInstr::VectorBinary { .. } | MirInstr::VectorUnary { .. })
        })
    })
}

fn is_quant_dot(function: &MirFunction) -> bool {
    let types = param_types(function);
    types.len() == 4
        && is_pointer_to(&types[0], is_i8)
        && is_pointer_to(&types[1], is_i8)
        && is_pointer_to(&types[2], is_i32)
        && is_i64(&types[3])
        && has_binary(function, BinaryOp::Multiply)
}

fn is_matmul(function: &MirFunction) -> bool {
    let types = param_types(function);
    types.len() == 4
        && is_pointer_to(&types[0], is_f32)
        && is_pointer_to(&types[1], is_f32)
        && is_pointer_to(&types[2], is_f32)
        && is_i64(&types[3])
        && has_binary(function, BinaryOp::Multiply)
        && !has_float_divide(function)
}

fn elementwise_kind(function: &MirFunction) -> Option<ElementwiseKind> {
    let types = param_types(function);
    if types.len() == 3
        && is_pointer_to(&types[0], is_f32)
        && is_pointer_to(&types[1], is_f32)
        && is_i64(&types[2])
    {
        return Some(ElementwiseKind::Copy);
    }
    if types.len() != 4
        || !is_pointer_to(&types[0], is_f32)
        || !is_pointer_to(&types[1], is_f32)
        || !is_pointer_to(&types[2], is_f32)
        || !is_i64(&types[3])
    {
        return None;
    }
    if has_float_compare(function) {
        return Some(ElementwiseKind::BiasRelu);
    }
    if has_float_divide(function) {
        return Some(ElementwiseKind::SiluLoss);
    }
    if has_binary(function, BinaryOp::Add) {
        return Some(ElementwiseKind::Add);
    }
    if has_binary(function, BinaryOp::Subtract) {
        return Some(ElementwiseKind::Sub);
    }
    if has_binary(function, BinaryOp::Multiply) {
        return Some(ElementwiseKind::Mul);
    }
    Some(ElementwiseKind::Add)
}

fn has_float_divide(function: &MirFunction) -> bool {
    has_float_binary(function, BinaryOp::Divide)
}

fn has_float_compare(function: &MirFunction) -> bool {
    function.blocks.iter().any(|block| {
        block.instrs.iter().any(|instr| match instr {
            MirInstr::Binary {
                op: BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual,
                left,
                ..
            } => matches!(vreg_ty(function, *left), Ty::F32),
            _ => false,
        })
    })
}

fn has_binary(function: &MirFunction, wanted: BinaryOp) -> bool {
    function.blocks.iter().any(|block| {
        block.instrs.iter().any(|instr| {
            matches!(instr, MirInstr::Binary { op, .. } if *op == wanted)
        })
    })
}

fn has_float_binary(function: &MirFunction, wanted: BinaryOp) -> bool {
    function.blocks.iter().any(|block| {
        block.instrs.iter().any(|instr| match instr {
            MirInstr::Binary { dest, op, .. } if *op == wanted => {
                matches!(vreg_ty(function, *dest), Ty::F32)
            }
            _ => false,
        })
    })
}
