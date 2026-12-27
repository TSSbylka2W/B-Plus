use crate::error::BackendError;
use crate::spirv::ctx::{Addr, FuncCtx, SlotVar, ValueVar, byte_size, pointee, spv_ty, vreg_id};
use crate::spirv::opcodes::*;
use bpc_mir::{MirFunction, MirInstr};
use bpc_typecheck::{Ty, VectorElement};
use std::collections::BTreeSet;

pub(crate) struct ScalarParam {
    pub index: u32,
    pub member: u32,
    pub ty: u32,
}

pub(crate) struct PcSetup {
    pub var: Option<u32>,
    pub params: Vec<ScalarParam>,
}

pub(crate) fn setup_params(ctx: &mut FuncCtx<'_>) -> Result<PcSetup, BackendError> {
    let params = ctx.function.params.clone();
    let mut scalars: Vec<(u32, Ty, u32)> = Vec::new();
    for param in params {
        let index = vreg_id(param)?;
        let ty = ctx.vreg_ty(index)?;
        if let Some(inner) = pointee(&ty) {
            let elem = inner.clone();
            let elem_ty = spv_ty(ctx.tt, ctx.em, &elem)?;
            let stride = byte_size(&elem)?;
            let width = storage_width(&elem);
            ctx.tt.ensure_storage_bits(ctx.em, width);
            let array_ty = ctx.tt.runtime_array(ctx.em, elem_ty, stride);
            let block_ty = ctx.tt.block_struct(ctx.em, &[(array_ty, 0)]);
            let block_ptr = ctx.tt.pointer(ctx.em, STORAGE_STORAGE_BUFFER, block_ty);
            let var = ctx.em.id();
            ctx.em.global_inst(OP_VARIABLE, &[block_ptr, var, STORAGE_STORAGE_BUFFER]);
            ctx.interface.push(var);
            let elem_ptr_ty = ctx.tt.pointer(ctx.em, STORAGE_STORAGE_BUFFER, elem_ty);
            ctx.addr.insert(
                index,
                Addr::Global {
                    var,
                    elem,
                    elem_ty,
                    elem_ptr_ty,
                    stride,
                    index: None,
                },
            );
        } else {
            let scalar_ty = spv_ty(ctx.tt, ctx.em, &ty)?;
            scalars.push((index, ty, scalar_ty));
        }
    }
    if scalars.is_empty() {
        return Ok(PcSetup { var: None, params: Vec::new() });
    }
    let mut members = Vec::with_capacity(scalars.len());
    let mut offset = 0u32;
    let mut info = Vec::with_capacity(scalars.len());
    for (member, (index, ty, ty_id)) in scalars.iter().enumerate() {
        let align = natural_align(ty)?;
        offset = align_up(offset, align)?;
        members.push((*ty_id, offset));
        offset = offset.saturating_add(byte_size(ty)?);
        let member_id = u32::try_from(member)
            .map_err(|_| BackendError::new("too many push-constant parameters"))?;
        info.push(ScalarParam { index: *index, member: member_id, ty: *ty_id });
    }
    let block_ty = ctx.tt.block_struct(ctx.em, &members);
    let block_ptr = ctx.tt.pointer(ctx.em, STORAGE_PUSH_CONSTANT, block_ty);
    let var = ctx.em.id();
    ctx.em.global_inst(OP_VARIABLE, &[block_ptr, var, STORAGE_PUSH_CONSTANT]);
    ctx.interface.push(var);
    Ok(PcSetup { var: Some(var), params: info })
}

pub(crate) fn address_vregs(function: &MirFunction) -> Result<BTreeSet<u32>, BackendError> {
    let mut set = BTreeSet::new();
    for param in &function.params {
        let index = vreg_id(*param)?;
        let idx = usize::try_from(index).unwrap_or(usize::MAX);
        if function.vregs.get(idx).is_some_and(|info| pointee(&info.ty).is_some()) {
            set.insert(index);
        }
    }
    loop {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                changed |= mark_address(instr, &mut set)?;
            }
        }
        if !changed {
            return Ok(set);
        }
    }
}

fn mark_address(instr: &MirInstr, set: &mut BTreeSet<u32>) -> Result<bool, BackendError> {
    match instr {
        MirInstr::SlotAddr { dest, .. } => Ok(set.insert(vreg_id(*dest)?)),
        MirInstr::Index { dest, base, .. } | MirInstr::Offset { dest, base, .. } => {
            let base_id = vreg_id(*base)?;
            if set.contains(&base_id) {
                Ok(set.insert(vreg_id(*dest)?))
            } else {
                Ok(false)
            }
        }
        MirInstr::Copy { dest, source } => {
            let source_id = vreg_id(*source)?;
            if set.contains(&source_id) {
                Ok(set.insert(vreg_id(*dest)?))
            } else {
                Ok(false)
            }
        }
        _ => Ok(false),
    }
}

pub(crate) fn setup_slots(ctx: &mut FuncCtx<'_>) -> Result<(), BackendError> {
    let slots: Vec<u32> = ctx.function.slots.iter().map(|slot| slot.bytes).collect();
    for bytes in slots {
        let words = bytes.saturating_add(3) / 4;
        let words = words.max(1);
        let length = ctx.tt.const_u32(ctx.em, words);
        let array_ty = ctx.tt.fixed_array(ctx.em, ctx.u32_ty, length);
        let block_ptr = ctx.tt.pointer(ctx.em, STORAGE_WORKGROUP, array_ty);
        let var = ctx.em.id();
        ctx.em.global_inst(OP_VARIABLE, &[block_ptr, var, STORAGE_WORKGROUP]);
        ctx.interface.push(var);
        ctx.slots.push(SlotVar { var, bytes });
    }
    Ok(())
}

pub(crate) fn setup_value_vars(
    ctx: &mut FuncCtx<'_>,
    addresses: &BTreeSet<u32>,
) -> Result<Vec<(u32, u32)>, BackendError> {
    let count = ctx.function.vregs.len();
    let mut emitted = Vec::new();
    for position in 0..count {
        let index = u32::try_from(position)
            .map_err(|_| BackendError::new("too many MIR vregs for SPIR-V"))?;
        if addresses.contains(&index) {
            continue;
        }
        let ty = ctx.vreg_ty(index)?;
        if matches!(ty, Ty::Void | Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_)) {
            continue;
        }
        let ty_id = spv_ty(ctx.tt, ctx.em, &ty)?;
        let ptr_ty = ctx.tt.pointer(ctx.em, STORAGE_FUNCTION, ty_id);
        let var = ctx.em.id();
        ctx.vars.insert(index, ValueVar { var, ty: ty_id });
        emitted.push((ptr_ty, var));
    }
    Ok(emitted)
}

fn storage_width(ty: &Ty) -> u32 {
    match ty {
        Ty::Int(kind) => kind.bits(),
        Ty::F32 | Ty::Bool => 32,
        Ty::F64 => 64,
        Ty::Vector { element, .. } => match element {
            VectorElement::Int(kind) => kind.bits(),
            VectorElement::F32 => 32,
            VectorElement::F64 => 64,
        },
        _ => 32,
    }
}

fn natural_align(ty: &Ty) -> Result<u32, BackendError> {
    let size = byte_size(ty)?;
    Ok(match ty {
        Ty::Vector { .. } => size.next_power_of_two().min(16),
        Ty::F64 => 8,
        Ty::Int(kind) if kind.bits() == 64 => 8,
        Ty::Bool => 4,
        _ => size.max(1),
    })
}

fn align_up(offset: u32, align: u32) -> Result<u32, BackendError> {
    if align == 0 {
        return Ok(offset);
    }
    let mask = align - 1;
    offset
        .checked_add(mask)
        .map(|value| value & !mask)
        .ok_or_else(|| BackendError::new("push-constant offset overflow"))
}
