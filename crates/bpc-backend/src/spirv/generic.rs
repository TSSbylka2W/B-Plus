use crate::error::BackendError;
use crate::spirv::cfg::{Cfg, Extra};
use crate::spirv::ctx::{Addr, FuncCtx, vreg_id};
use crate::spirv::emitter::Emitter;
use crate::spirv::opcodes::*;
use crate::spirv::setup::{PcSetup, address_vregs, setup_params, setup_slots, setup_value_vars};
use crate::spirv::types::TypeTable;
use crate::spirv::SpirvOptions;
use bpc_mir::{MirFunction, MirInstr, MirTerminator, MirVReg};
use std::collections::HashMap;

pub(crate) fn emit_kernel(
    em: &mut Emitter,
    tt: &mut TypeTable,
    function: &MirFunction,
    options: &SpirvOptions,
    entry_id: u32,
) -> Result<(), BackendError> {
    let cfg = Cfg::build(em, function)?;
    let void_ty = tt.void(em);
    let bool_ty = tt.bool_ty(em);
    let u32_ty = tt.int(em, 32, false);
    let mut ctx = FuncCtx {
        em,
        tt,
        function,
        addr: HashMap::new(),
        vars: HashMap::new(),
        slots: Vec::new(),
        interface: Vec::new(),
        void_ty,
        bool_ty,
        u32_ty,
    };
    let pc = setup_params(&mut ctx)?;
    let addresses = address_vregs(function)?;
    let vars = setup_value_vars(&mut ctx, &addresses)?;
    setup_slots(&mut ctx)?;
    ctx.em.entry_point(entry_id, &function.name, &ctx.interface);
    ctx.em.execution_mode(entry_id, MODE_LOCAL_SIZE, &options.local_size);
    let fn_ty = ctx.tt.function_void(ctx.em);
    ctx.em.fn_inst(OP_FUNCTION, &[ctx.void_ty, entry_id, 0, fn_ty]);
    emit_blocks(&mut ctx, &cfg, &pc, &vars)?;
    ctx.em.fn_inst(OP_FUNCTION_END, &[]);
    Ok(())
}

fn emit_blocks(
    ctx: &mut FuncCtx<'_>,
    cfg: &Cfg,
    pc: &PcSetup,
    vars: &[(u32, u32)],
) -> Result<(), BackendError> {
    let entry = ctx.function.entry.index();
    for &node in &cfg.order {
        let label = cfg.label(node)?;
        ctx.em.fn_inst(OP_LABEL, &[label]);
        if node == entry {
            for &(ptr_ty, var) in vars {
                ctx.em.fn_inst(OP_VARIABLE, &[ptr_ty, var, STORAGE_FUNCTION]);
            }
            emit_pc_prologue(ctx, pc)?;
        }
        if let Some(block) = ctx.function.blocks.get(node) {
            for instr in &block.instrs {
                emit_instr(ctx, instr)?;
            }
        }
        emit_terminator(ctx, cfg, node)?;
    }
    for (offset, extra) in cfg.extras.iter().enumerate() {
        let label = cfg.label(cfg.original + offset)?;
        ctx.em.fn_inst(OP_LABEL, &[label]);
        match extra {
            Extra::Return => ctx.em.fn_inst(OP_RETURN, &[]),
            Extra::Branch(target) => {
                let target_label = cfg.label(*target)?;
                ctx.em.fn_inst(OP_BRANCH, &[target_label]);
            }
        }
    }
    Ok(())
}

fn emit_pc_prologue(ctx: &mut FuncCtx<'_>, pc: &PcSetup) -> Result<(), BackendError> {
    let Some(var) = pc.var else {
        return Ok(());
    };
    for param in &pc.params {
        let ptr_ty = ctx.tt.pointer(ctx.em, STORAGE_PUSH_CONSTANT, param.ty);
        let member = ctx.tt.const_u32(ctx.em, param.member);
        let ptr = ctx.result_op(OP_ACCESS_CHAIN, ptr_ty, &[var, member]);
        let value = ctx.result_op(OP_LOAD, param.ty, &[ptr]);
        ctx.store_var(param.index, value)?;
    }
    Ok(())
}

fn emit_instr(ctx: &mut FuncCtx<'_>, instr: &MirInstr) -> Result<(), BackendError> {
    match instr {
        MirInstr::Const { dest, value } => ctx.emit_const(vreg_id(*dest)?, value),
        MirInstr::Copy { dest, source } => emit_copy(ctx, *dest, *source),
        MirInstr::Binary { dest, op, left, right } => {
            ctx.emit_binary(vreg_id(*dest)?, *op, vreg_id(*left)?, vreg_id(*right)?)
        }
        MirInstr::Unary { dest, op, operand } => {
            ctx.emit_unary(vreg_id(*dest)?, *op, vreg_id(*operand)?)
        }
        MirInstr::Cast { dest, operand, target } => {
            ctx.emit_cast(vreg_id(*dest)?, vreg_id(*operand)?, target)
        }
        MirInstr::Select { dest, condition, then_value, else_value } => ctx.emit_select(
            vreg_id(*dest)?,
            vreg_id(*condition)?,
            vreg_id(*then_value)?,
            vreg_id(*else_value)?,
        ),
        MirInstr::VectorBinary { dest, op, left, right, ty } => ctx.emit_vector_binary(
            vreg_id(*dest)?,
            *op,
            vreg_id(*left)?,
            vreg_id(*right)?,
            ty,
        ),
        MirInstr::VectorUnary { dest, op, operand, ty } => {
            ctx.emit_vector_unary(vreg_id(*dest)?, *op, vreg_id(*operand)?, ty)
        }
        MirInstr::SlotAddr { dest, slot } => {
            ctx.emit_slot_addr(vreg_id(*dest)?, slot.index())
        }
        MirInstr::Index { dest, base, index, scale } => ctx.emit_index(
            vreg_id(*dest)?,
            vreg_id(*base)?,
            vreg_id(*index)?,
            *scale,
        ),
        MirInstr::Offset { dest, base, bytes } => {
            ctx.emit_offset(vreg_id(*dest)?, vreg_id(*base)?, *bytes)
        }
        MirInstr::Load { dest, address, ty } => {
            ctx.emit_load(vreg_id(*dest)?, vreg_id(*address)?, ty)
        }
        MirInstr::Store { address, value, ty } => {
            ctx.emit_store(vreg_id(*address)?, vreg_id(*value)?, ty)
        }
        MirInstr::MemCopy { dest, source, bytes } => {
            ctx.emit_mem_copy(vreg_id(*dest)?, vreg_id(*source)?, *bytes)
        }
        MirInstr::Zero { address, bytes } => ctx.emit_zero(vreg_id(*address)?, *bytes),
        MirInstr::BoundsCheck { .. } | MirInstr::Prefetch { .. } => Ok(()),
        other => Err(BackendError::new(format!(
            "unsupported MIR instruction in SPIR-V: {other:?}"
        ))),
    }
}

fn emit_copy(ctx: &mut FuncCtx<'_>, dest: MirVReg, source: MirVReg) -> Result<(), BackendError> {
    let dest_id = vreg_id(dest)?;
    let source_id = vreg_id(source)?;
    if let Ok(address) = ctx.addr_of(source_id) {
        if matches!(address, Addr::Global { .. } | Addr::Slot { .. }) {
            ctx.addr.insert(dest_id, address);
            return Ok(());
        }
    }
    let value = ctx.load_var(source_id)?;
    ctx.store_var(dest_id, value.id)
}

fn emit_terminator(ctx: &mut FuncCtx<'_>, cfg: &Cfg, node: usize) -> Result<(), BackendError> {
    let Some(block) = ctx.function.blocks.get(node) else {
        return Err(BackendError::new("missing MIR block for SPIR-V terminator"));
    };
    let Some(terminator) = &block.terminator else {
        return Err(BackendError::new("MIR block has no terminator"));
    };
    emit_merge(ctx, cfg, node);
    match terminator {
        MirTerminator::Goto(target) => {
            let dest = redirect(cfg, node, target.index());
            let label = cfg.label(dest)?;
            ctx.em.fn_inst(OP_BRANCH, &[label]);
        }
        MirTerminator::Branch { condition, then_block, else_block } => {
            let then_index = then_block.index();
            let else_index = else_block.index();
            if then_index == else_index {
                let label = cfg.label(redirect(cfg, node, then_index))?;
                ctx.em.fn_inst(OP_BRANCH, &[label]);
            } else {
                let value = ctx.load_var(vreg_id(*condition)?)?;
                let then_dest = redirect(cfg, node, then_index);
                let else_dest = redirect(cfg, node, else_index);
                let then_label = cfg.label(then_dest)?;
                let else_label = cfg.label(else_dest)?;
                ctx.em
                    .fn_inst(OP_BRANCH_CONDITIONAL, &[value.id, then_label, else_label]);
            }
        }
        MirTerminator::Return(None) => ctx.em.fn_inst(OP_RETURN, &[]),
        MirTerminator::Return(Some(_)) => {
            return Err(BackendError::new(
                "SPIR-V compute entry points cannot return a value",
            ));
        }
        MirTerminator::Unreachable => ctx.em.fn_inst(OP_UNREACHABLE, &[]),
    }
    Ok(())
}

fn emit_merge(ctx: &mut FuncCtx<'_>, cfg: &Cfg, node: usize) {
    if let Some(info) = cfg.loops.get(&node) {
        if let (Ok(merge), Ok(cont)) =
            (cfg.label(info.merge), cfg.label(info.continue_target))
        {
            ctx.em
                .fn_inst(OP_LOOP_MERGE, &[merge, cont, LOOP_CONTROL_NONE]);
        }
    } else if let Some(merge_index) = cfg.merges.get(&node) {
        if let Ok(merge) = cfg.label(*merge_index) {
            ctx.em
                .fn_inst(OP_SELECTION_MERGE, &[merge, SELECTION_CONTROL_NONE]);
        }
    }
}

fn redirect(cfg: &Cfg, node: usize, target: usize) -> usize {
    cfg.redirect.get(&(node, target)).copied().unwrap_or(target)
}
