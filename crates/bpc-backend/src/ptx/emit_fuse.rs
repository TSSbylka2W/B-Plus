use crate::ptx::emit::FnEmit;
use crate::ptx::types::vreg_ty;
use bpc_mir::{MirFunction, MirInstr, MirVReg};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

pub(crate) fn fusion_map(
    function: &MirFunction,
) -> (
    HashMap<MirVReg, (MirVReg, MirVReg, MirVReg)>,
    HashSet<MirVReg>,
) {
    let mut uses: HashMap<MirVReg, usize> = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            for_each_source(instr, |source| {
                *uses.entry(source).or_insert(0) += 1;
            });
        }
    }
    let mut map = HashMap::new();
    let mut fused = HashSet::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            let MirInstr::Binary {
                dest,
                op: BinaryOp::Add,
                left,
                right,
            } = instr
            else {
                continue;
            };
            let ty = vreg_ty(function, *dest);
            if !matches!(ty, Ty::F32 | Ty::F64) {
                continue;
            }
            for (candidate, addend) in [(*left, *right), (*right, *left)] {
                if uses.get(&candidate).copied().unwrap_or(0) != 1 {
                    continue;
                }
                let Some((a, b)) = multiply_definition(function, candidate) else {
                    continue;
                };
                if vreg_ty(function, candidate) == ty && fused.insert(candidate) {
                    map.insert(*dest, (a, b, addend));
                }
            }
        }
    }
    (map, fused)
}

fn multiply_definition(function: &MirFunction, vreg: MirVReg) -> Option<(MirVReg, MirVReg)> {
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Binary {
                dest,
                op: BinaryOp::Multiply,
                left,
                right,
            } = instr
                && *dest == vreg
            {
                return Some((*left, *right));
            }
        }
    }
    None
}

fn for_each_source(instr: &MirInstr, mut visit: impl FnMut(MirVReg)) {
    match instr {
        MirInstr::Copy { source, .. } => visit(*source),
        MirInstr::Binary { left, right, .. } => {
            visit(*left);
            visit(*right);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => visit(*operand),
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            visit(*condition);
            visit(*then_value);
            visit(*else_value);
        }
        MirInstr::Index { base, index, .. } => {
            visit(*base);
            visit(*index);
        }
        MirInstr::Offset { base, .. } => visit(*base),
        MirInstr::Load { address, .. } => visit(*address),
        MirInstr::Store { address, value, .. } => {
            visit(*address);
            visit(*value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            visit(*dest);
            visit(*source);
        }
        MirInstr::Zero { address, .. } | MirInstr::Prefetch { address, .. } => visit(*address),
        MirInstr::BoundsCheck { index, length } => {
            visit(*index);
            visit(*length);
        }
        MirInstr::VectorBinary { left, right, .. } => {
            visit(*left);
            visit(*right);
        }
        MirInstr::VectorUnary { operand, .. } => visit(*operand),
        MirInstr::VectorCompare { left, right, .. } => {
            visit(*left);
            visit(*right);
        }
        _ => {}
    }
}

pub(crate) fn is_fused_dest(emit: &FnEmit<'_>, instr: &MirInstr) -> bool {
    match instr {
        MirInstr::Binary {
            dest,
            op: BinaryOp::Multiply,
            ..
        } => emit.fused.contains(dest),
        _ => false,
    }
}
