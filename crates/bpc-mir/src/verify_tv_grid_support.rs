use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirProgram, MirTerminator};
use crate::verify_tv::eval_impl::vreg_ty;
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

pub(super) const MAX_MEM_OP: u64 = 4096;

pub(super) fn check_supported(
    program: &MirProgram,
    function: &MirFunction,
    refs: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Option<()> {
    for block in &function.blocks {
        for instr in &block.instrs {
            instr_supported(program, function, instr, refs, builtins)?;
        }
        let terminator = block.terminator.as_ref()?;
        match terminator {
            MirTerminator::Goto(target) => {
                if target.index() >= function.blocks.len() {
                    return None;
                }
            }
            MirTerminator::Branch {
                then_block,
                else_block,
                ..
            } => {
                if then_block.index() >= function.blocks.len()
                    || else_block.index() >= function.blocks.len()
                {
                    return None;
                }
            }
            MirTerminator::Return(_) | MirTerminator::Unreachable => {}
        }
    }
    Some(())
}

fn instr_supported(
    program: &MirProgram,
    function: &MirFunction,
    instr: &MirInstr,
    refs: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Option<()> {
    match instr {
        MirInstr::Const {
            value: MirConst::Int(_),
            ..
        }
        | MirInstr::Copy { .. }
        | MirInstr::Select { .. }
        | MirInstr::MulHigh { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Index { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. }
        | MirInstr::FuncAddr { .. } => Some(()),
        MirInstr::Binary { left, .. } => (!vreg_ty(function, *left).is_float()).then_some(()),
        MirInstr::Unary { operand, .. } => (!vreg_ty(function, *operand).is_float()).then_some(()),
        MirInstr::Cast {
            operand, target, ..
        } => (!vreg_ty(function, *operand).is_float() && !target.is_float()).then_some(()),
        MirInstr::SlotAddr { slot, .. } => (slot.index() < function.slots.len()).then_some(()),
        MirInstr::GlobalAddr { global, .. } => {
            (global.index() < program.globals.len()).then_some(())
        }
        MirInstr::Load { ty, .. } | MirInstr::Store { ty, .. } => {
            (ty.is_scalar() && !ty.is_float()).then_some(())
        }
        MirInstr::Zero { bytes, .. } | MirInstr::MemCopy { bytes, .. } => {
            (*bytes <= MAX_MEM_OP).then_some(())
        }
        MirInstr::Call { callee, .. } => {
            let id = refs.get(callee)?;
            let kind = builtins.get(id)?;
            supported_builtin(*kind).then_some(())
        }
        _ => None,
    }
}

fn supported_builtin(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::GpuGlobalId
            | BuiltinFunction::GpuThreadX
            | BuiltinFunction::GpuThreadY
            | BuiltinFunction::GpuThreadZ
            | BuiltinFunction::GpuBlockX
            | BuiltinFunction::GpuBlockY
            | BuiltinFunction::GpuBlockZ
            | BuiltinFunction::GpuBlockDimX
            | BuiltinFunction::GpuBlockDimY
            | BuiltinFunction::GpuBlockDimZ
            | BuiltinFunction::GpuGridDimX
            | BuiltinFunction::GpuGridDimY
            | BuiltinFunction::GpuGridDimZ
            | BuiltinFunction::GpuSharedBase
            | BuiltinFunction::GpuBarrier
            | BuiltinFunction::GpuClock
            | BuiltinFunction::GpuPopc
            | BuiltinFunction::GpuDp4a
            | BuiltinFunction::GpuAtomicAddI64
            | BuiltinFunction::GpuAtomicCasI64
    )
}
