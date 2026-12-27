use crate::error::BackendError;
use crate::spirv::ctx::{
    Addr, BuiltinUsage, FuncCtx, SlotVar, ValueVar, byte_size, pointee, spv_ty, vreg_id,
};
use crate::spirv::opcodes::*;
use bpc_hir::BuiltinFunction;
use bpc_mir::{MirFunction, MirInstr};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty, VectorElement};
use std::collections::{BTreeSet, HashMap};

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
            let (elem, stride) = storage_element(inner)?;
            let elem_ty = spv_ty(ctx.tt, ctx.em, &elem)?;
            ctx.tt.ensure_storage_bits(ctx.em, storage_width(inner));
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
                    byte_offset: None,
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

fn storage_element(inner: &Ty) -> Result<(Ty, u32), BackendError> {
    match inner {
        Ty::Int(kind) => Ok((Ty::Int(*kind), kind.bits() / 8)),
        Ty::F32 => Ok((Ty::F32, 4)),
        Ty::F64 => Ok((Ty::F64, 8)),
        Ty::Bool => Ok((Ty::Int(IntKind::U32), 4)),
        Ty::Vector { element, .. } => {
            let elem = match element {
                VectorElement::Int(kind) => Ty::Int(*kind),
                VectorElement::F32 => Ty::F32,
                VectorElement::F64 => Ty::F64,
            };
            let size = byte_size(&elem)?;
            Ok((elem, size))
        }
        _ => Err(BackendError::new(format!(
            "unsupported SPIR-V buffer element type `{inner:?}`"
        ))),
    }
}

pub(crate) fn scan_builtin_usage(
    function: &MirFunction,
    targets: &[Option<bpc_hir::FunctionId>],
    builtins: &HashMap<bpc_hir::FunctionId, BuiltinFunction>,
) -> BuiltinUsage {
    let mut usage = BuiltinUsage {
        local_id: false,
        workgroup_id: false,
        num_workgroups: false,
        shared: false,
    };
    for block in &function.blocks {
        for instr in &block.instrs {
            let MirInstr::Call { callee, .. } = instr else {
                continue;
            };
            let Some(kind) = targets
                .get(callee.index())
                .copied()
                .flatten()
                .and_then(|id| builtins.get(&id).copied())
            else {
                continue;
            };
            match kind {
                BuiltinFunction::GpuGlobalId => {
                    usage.local_id = true;
                    usage.workgroup_id = true;
                }
                BuiltinFunction::GpuThreadX
                | BuiltinFunction::GpuThreadY
                | BuiltinFunction::GpuThreadZ => usage.local_id = true,
                BuiltinFunction::GpuBlockX
                | BuiltinFunction::GpuBlockY
                | BuiltinFunction::GpuBlockZ => usage.workgroup_id = true,
                BuiltinFunction::GpuGridDimX
                | BuiltinFunction::GpuGridDimY
                | BuiltinFunction::GpuGridDimZ => usage.num_workgroups = true,
                BuiltinFunction::GpuSharedBase => usage.shared = true,
                _ => {}
            }
        }
    }
    usage
}

fn input_vec3(ctx: &mut FuncCtx<'_>, builtin: u32) -> u32 {
    let vec3 = ctx.tt.vector(ctx.em, ctx.u32_ty, 3);
    let ptr_ty = ctx.tt.pointer(ctx.em, STORAGE_INPUT, vec3);
    let var = ctx.em.id();
    ctx.em.global_inst(OP_VARIABLE, &[ptr_ty, var, STORAGE_INPUT]);
    ctx.em.decorate(var, DECORATION_BUILT_IN, &[builtin]);
    ctx.interface.push(var);
    var
}

pub(crate) fn setup_builtin_vars(
    ctx: &mut FuncCtx<'_>,
    usage: &BuiltinUsage,
) -> Result<(), BackendError> {
    if usage.local_id {
        ctx.local_id_var = Some(input_vec3(ctx, BUILT_IN_LOCAL_INVOCATION_ID));
    }
    if usage.workgroup_id {
        ctx.workgroup_id_var = Some(input_vec3(ctx, BUILT_IN_WORKGROUP_ID));
    }
    if usage.num_workgroups {
        ctx.num_workgroups_var = Some(input_vec3(ctx, BUILT_IN_NUM_WORKGROUPS));
    }
    if usage.shared {
        let words = ctx.const_u32(16384 / 4);
        let array_ty = ctx.tt.fixed_array(ctx.em, ctx.u32_ty, words);
        let block_ptr = ctx.tt.pointer(ctx.em, STORAGE_WORKGROUP, array_ty);
        let var = ctx.em.id();
        ctx.em.global_inst(OP_VARIABLE, &[block_ptr, var, STORAGE_WORKGROUP]);
        ctx.interface.push(var);
        ctx.shared_var = Some(var);
    }
    Ok(())
}

pub(crate) fn address_vregs(
    function: &MirFunction,
    targets: &[Option<bpc_hir::FunctionId>],
    builtins: &HashMap<bpc_hir::FunctionId, BuiltinFunction>,
) -> Result<BTreeSet<u32>, BackendError> {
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
                changed |= mark_address(instr, &mut set, targets, builtins)?;
            }
        }
        if !changed {
            return Ok(set);
        }
    }
}

fn mark_address(
    instr: &MirInstr,
    set: &mut BTreeSet<u32>,
    targets: &[Option<bpc_hir::FunctionId>],
    builtins: &HashMap<bpc_hir::FunctionId, BuiltinFunction>,
) -> Result<bool, BackendError> {
    match instr {
        MirInstr::SlotAddr { dest, .. } | MirInstr::GlobalAddr { dest, .. } => {
            Ok(set.insert(vreg_id(*dest)?))
        }
        MirInstr::Index { dest, base, .. } | MirInstr::Offset { dest, base, .. } => {
            let base_id = vreg_id(*base)?;
            if set.contains(&base_id) {
                Ok(set.insert(vreg_id(*dest)?))
            } else {
                Ok(false)
            }
        }
        MirInstr::Copy { dest, source } | MirInstr::Cast { dest, operand: source, .. } => {
            let source_id = vreg_id(*source)?;
            if set.contains(&source_id) {
                Ok(set.insert(vreg_id(*dest)?))
            } else {
                Ok(false)
            }
        }
        MirInstr::Call {
            dest: Some(dest),
            callee,
            ..
        } => {
            let kind = targets
                .get(callee.index())
                .copied()
                .flatten()
                .and_then(|id| builtins.get(&id).copied());
            if kind == Some(BuiltinFunction::GpuSharedBase) {
                Ok(set.insert(vreg_id(*dest)?))
            } else {
                Ok(false)
            }
        }
        MirInstr::Binary {
            dest,
            op: BinaryOp::Add | BinaryOp::Subtract,
            left,
            right,
        } => {
            let left_is = set.contains(&vreg_id(*left)?);
            let right_is = set.contains(&vreg_id(*right)?);
            if left_is || (right_is && matches!(instr, MirInstr::Binary { op: BinaryOp::Add, .. }))
            {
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
        let length = ctx.const_u32(words);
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
        if matches!(
            ty,
            Ty::Void | Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::Fn { .. }
        ) {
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
