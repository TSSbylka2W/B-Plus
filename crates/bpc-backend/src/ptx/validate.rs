use crate::error::BackendError;
use crate::ptx::flow::{self, State, range};
use crate::ptx::types::is_pointer;
use bpc_mir::{MirConst, MirFunction, MirInstr, MirVReg};
use bpc_typecheck::Ty;

pub(crate) fn validate_function(function: &MirFunction) -> Result<(), BackendError> {
    if function.sret.is_some() {
        return Err(BackendError::new(format!(
            "kernel `{}` uses aggregate return storage, which PTX does not support",
            function.name
        )));
    }
    validate_signature(function)?;
    let flow = flow::analyze(function)?;
    for (block_index, block) in function.blocks.iter().enumerate() {
        let Some(state) = flow.in_states.get(block_index).and_then(Clone::clone) else {
            continue;
        };
        let mut state = state;
        for (index, instr) in block.instrs.iter().enumerate() {
            check_instr(function, block_index, index, instr, &state)?;
            flow::transfer_instr(function, &mut state, instr);
        }
    }
    Ok(())
}

fn validate_signature(function: &MirFunction) -> Result<(), BackendError> {
    for param in &function.params {
        let Some(info) = function.vregs.get(param.index()) else {
            return Err(BackendError::new(format!(
                "kernel `{}` has a parameter without type metadata",
                function.name
            )));
        };
        let allowed = info.ty.is_integer()
            || matches!(info.ty, Ty::F32 | Ty::F64 | Ty::Bool)
            || is_pointer(&info.ty)
            || matches!(info.ty, Ty::Vector { .. });
        if !allowed {
            return Err(BackendError::new(format!(
                "kernel `{}` has unsupported parameter type {:?}",
                function.name, info.ty
            )));
        }
    }
    Ok(())
}

fn check_instr(
    function: &MirFunction,
    block: usize,
    index: usize,
    instr: &MirInstr,
    state: &State,
) -> Result<(), BackendError> {
    match instr {
        MirInstr::BoundsCheck { index: slot, length } => check_bounds(function, block, index, *slot, *length, state),
        MirInstr::Index { index: slot, .. } => check_index(function, block, index, *slot, state),
        MirInstr::Const { value, .. } => match value {
            MirConst::Int(_) | MirConst::Float(_) | MirConst::Null => Ok(()),
            _ => Err(BackendError::new(format!(
                "kernel `{}` block b{block}: constant kind {:?} is not supported in PTX",
                function.name, value
            ))),
        },
        MirInstr::Call { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::LoadBe { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::ReadEvent { .. }
        | MirInstr::VectorSimd { .. }
        | MirInstr::ScanEq { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::VectorCompare { .. }
        | MirInstr::GlobalAddr { .. } => Err(BackendError::new(format!(
            "kernel `{}` block b{block}: instruction at {index} is not supported by the PTX backend",
            function.name
        ))),
        MirInstr::Load { ty: Ty::Void, .. } => Ok(()),
        _ => Ok(()),
    }
}

fn check_bounds(
    function: &MirFunction,
    block: usize,
    index: usize,
    slot: MirVReg,
    length: MirVReg,
    state: &State,
) -> Result<(), BackendError> {
    let index_range = range(state, slot);
    let length_range = range(state, length);
    let proven = index_range.is_finite()
        && index_range.lo >= 0
        && length_range.is_finite()
        && length_range.lo >= 0
        && index_range.hi < length_range.hi.max(1);
    if proven {
        Ok(())
    } else {
        Err(BackendError::new(format!(
            "kernel `{}` block b{block}: runtime bounds check at {index} cannot be removed; index range [{}, {}] is not proven inside range [{}, {}]",
            function.name, index_range.lo, index_range.hi, length_range.lo, length_range.hi
        )))
    }
}

fn check_index(
    function: &MirFunction,
    block: usize,
    index: usize,
    slot: MirVReg,
    state: &State,
) -> Result<(), BackendError> {
    let value = range(state, slot);
    if value.is_finite() && value.lo >= 0 {
        Ok(())
    } else {
        Err(BackendError::new(format!(
            "kernel `{}` block b{block}: cannot prove static non-negative bounds for memory index at {index} (range [{}, {}]); add a static range to the loop bound or parameter",
            function.name, value.lo, value.hi
        )))
    }
}
