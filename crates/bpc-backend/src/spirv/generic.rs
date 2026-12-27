use crate::error::BackendError;
use crate::gpu_fma::FmaPlan;
use crate::spirv::SpirvOptions;
use crate::spirv::cfg::{Cfg, Extra};
use crate::spirv::ctx::{Addr, FuncCtx, vreg_id};
use crate::spirv::emitter::Emitter;
use crate::spirv::opcodes::{
    LOOP_CONTROL_NONE, MODE_LOCAL_SIZE, OP_ACCESS_CHAIN, OP_BRANCH, OP_BRANCH_CONDITIONAL,
    OP_FUNCTION, OP_FUNCTION_END, OP_LABEL, OP_LOAD, OP_LOOP_MERGE, OP_RETURN, OP_SELECTION_MERGE,
    OP_UNREACHABLE, OP_VARIABLE, SELECTION_CONTROL_NONE, STORAGE_FUNCTION, STORAGE_PUSH_CONSTANT,
};
use crate::spirv::scan::scan_builtin_usage;
use crate::spirv::setup::{
    PcSetup, address_vregs, setup_builtin_vars, setup_params, setup_slots, setup_value_vars,
};
use crate::spirv::types::TypeTable;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirGlobal, MirInstr, MirTerminator, MirVReg};
use std::collections::HashMap;
use std::hash::BuildHasher;

pub struct KernelInput<'a> {
    pub function: &'a MirFunction,
    pub options: &'a SpirvOptions,
    pub entry_id: u32,
    pub targets: &'a [Option<FunctionId>],
    pub globals: &'a [MirGlobal],
}

pub fn emit_kernel<S: BuildHasher>(
    em: &mut Emitter,
    tt: &mut TypeTable,
    input: &KernelInput<'_>,
    builtins: &HashMap<FunctionId, BuiltinFunction, S>,
) -> Result<(), BackendError> {
    let builtins: HashMap<FunctionId, BuiltinFunction> =
        builtins.iter().map(|(id, kind)| (*id, *kind)).collect();
    let builtins = &builtins;
    let function = input.function;
    let options = input.options;
    let entry_id = input.entry_id;
    let targets = input.targets;
    let globals = input.globals;
    let cfg = Cfg::build(em, function)?;
    let void_ty = tt.void(em);
    let bool_ty = tt.bool_ty(em);
    let u32_ty = tt.int(em, 32, false);
    let i64_ty = tt.int(em, 64, true);
    let f32_ty = tt.float(em, 32);
    let usage = scan_builtin_usage(function, targets, builtins);
    let mut ctx = FuncCtx {
        em,
        tt,
        function,
        builtins,
        targets,
        globals,
        fma: FmaPlan::build(function),
        local_size: options.local_size,
        addr: HashMap::new(),
        vars: HashMap::new(),
        slots: Vec::new(),
        interface: Vec::new(),
        void_ty,
        bool_ty,
        u32_ty,
        i64_ty,
        f32_ty,
        local_id_var: None,
        workgroup_id_var: None,
        num_workgroups_var: None,
        shared_var: None,
    };
    let pc = setup_params(&mut ctx)?;
    setup_builtin_vars(&mut ctx, &usage)?;
    let addresses = address_vregs(function, targets, builtins)?;
    let vars = setup_value_vars(&mut ctx, &addresses)?;
    setup_slots(&mut ctx)?;
    let fn_ty = ctx.tt.function_void(ctx.em);
    ctx.em
        .fn_inst(OP_FUNCTION, &[ctx.void_ty, entry_id, 0, fn_ty]);
    emit_blocks(&mut ctx, &cfg, &pc, &vars)?;
    ctx.em.fn_inst(OP_FUNCTION_END, &[]);
    ctx.em.entry_point(entry_id, &function.name, &ctx.interface);
    ctx.em
        .execution_mode(entry_id, MODE_LOCAL_SIZE, &options.local_size);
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
                ctx.em
                    .fn_inst(OP_VARIABLE, &[ptr_ty, var, STORAGE_FUNCTION]);
            }
            emit_pc_prologue(ctx, pc)?;
        }
        if let Some(block) = ctx.function.blocks.get(node) {
            for instr in &block.instrs {
                if ctx.fma.should_skip(instr) {
                    continue;
                }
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
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => ctx.emit_binary(vreg_id(*dest)?, *op, vreg_id(*left)?, vreg_id(*right)?),
        MirInstr::MulHigh { dest, left, right } => {
            ctx.emit_mul_high(vreg_id(*dest)?, vreg_id(*left)?, vreg_id(*right)?)
        }
        MirInstr::Unary { dest, op, operand } => {
            ctx.emit_unary(vreg_id(*dest)?, *op, vreg_id(*operand)?)
        }
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => ctx.emit_cast(vreg_id(*dest)?, vreg_id(*operand)?, target),
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => ctx.emit_select(
            vreg_id(*dest)?,
            vreg_id(*condition)?,
            vreg_id(*then_value)?,
            vreg_id(*else_value)?,
        ),
        MirInstr::SlotAddr { dest, slot } => ctx.emit_slot_addr(vreg_id(*dest)?, slot.index()),
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => ctx.emit_index(vreg_id(*dest)?, vreg_id(*base)?, vreg_id(*index)?, *scale),
        MirInstr::Offset { dest, base, bytes } => {
            ctx.emit_offset(vreg_id(*dest)?, vreg_id(*base)?, *bytes)
        }
        MirInstr::Load { dest, address, ty } => {
            ctx.emit_load(vreg_id(*dest)?, vreg_id(*address)?, ty)
        }
        MirInstr::Store { address, value, ty } => {
            ctx.emit_store(vreg_id(*address)?, vreg_id(*value)?, ty)
        }
        MirInstr::Call {
            dest, callee, args, ..
        } => ctx.emit_call(*dest, *callee, args),
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => ctx.emit_mem_copy(vreg_id(*dest)?, vreg_id(*source)?, *bytes),
        MirInstr::Zero { address, bytes } => ctx.emit_zero(vreg_id(*address)?, *bytes),
        MirInstr::BoundsCheck { .. } | MirInstr::Prefetch { .. } | MirInstr::FuncAddr { .. } => {
            Ok(())
        }
        MirInstr::GlobalAddr { dest, global } => {
            ctx.emit_global_addr(vreg_id(*dest)?, global.index())
        }
        MirInstr::LoadBe {
            dest,
            address,
            kind,
        } => ctx.emit_load_be(vreg_id(*dest)?, vreg_id(*address)?, *kind),
        MirInstr::StoreBe {
            address,
            value,
            kind,
        } => ctx.emit_store_be(vreg_id(*address)?, vreg_id(*value)?, *kind),
        MirInstr::VectorBinary { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::VectorCompare { .. }
        | MirInstr::ScanEq { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::VectorSimd { .. } => emit_vector_instr(ctx, instr),
        MirInstr::Opaque { name, .. } => Err(BackendError::new(format!(
            "unsupported MIR instruction in SPIR-V: opaque `{name}`"
        ))),
        MirInstr::ReadEvent { .. } => Err(BackendError::new(
            "unsupported MIR instruction in SPIR-V: read_event",
        )),
    }
}

fn emit_vector_instr(ctx: &mut FuncCtx<'_>, instr: &MirInstr) -> Result<(), BackendError> {
    match instr {
        MirInstr::VectorBinary {
            dest,
            op,
            left,
            right,
            ty,
        } => ctx.emit_vector_binary(vreg_id(*dest)?, *op, vreg_id(*left)?, vreg_id(*right)?, ty),
        MirInstr::VectorUnary {
            dest,
            op,
            operand,
            ty,
        } => ctx.emit_vector_unary(vreg_id(*dest)?, *op, vreg_id(*operand)?, ty),
        MirInstr::VectorCompare {
            dest,
            op,
            left,
            right,
            ty,
        } => ctx.emit_vector_compare(vreg_id(*dest)?, *op, vreg_id(*left)?, vreg_id(*right)?, ty),
        MirInstr::ScanEq {
            dest,
            source,
            byte,
            ty,
        } => ctx.emit_scan_eq(vreg_id(*dest)?, vreg_id(*source)?, vreg_id(*byte)?, ty),
        MirInstr::ShuffleLut {
            dest,
            data,
            table,
            ty,
        } => ctx.emit_shuffle_lut(vreg_id(*dest)?, vreg_id(*data)?, vreg_id(*table)?, ty),
        MirInstr::VectorSimd {
            dest,
            kind,
            left,
            right,
            ty,
        } => ctx.emit_vector_simd(
            vreg_id(*dest)?,
            *kind,
            vreg_id(*left)?,
            vreg_id(*right)?,
            ty,
        ),
        _ => Ok(()),
    }
}

fn emit_copy(ctx: &mut FuncCtx<'_>, dest: MirVReg, source: MirVReg) -> Result<(), BackendError> {
    let dest_id = vreg_id(dest)?;
    let source_id = vreg_id(source)?;
    if let Ok(address) = ctx.addr_of(source_id)
        && matches!(address, Addr::Global { .. } | Addr::Memory { .. })
    {
        ctx.addr.insert(dest_id, address);
        return Ok(());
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
        MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        } => {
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
    if let Some(info) = cfg.loops.get(&node)
        && let (Ok(merge), Ok(cont)) = (cfg.label(info.merge), cfg.label(info.continue_target))
    {
        ctx.em
            .fn_inst(OP_LOOP_MERGE, &[merge, cont, LOOP_CONTROL_NONE]);
    } else if let Some(merge_index) = cfg.merges.get(&node)
        && let Ok(merge) = cfg.label(*merge_index)
    {
        ctx.em
            .fn_inst(OP_SELECTION_MERGE, &[merge, SELECTION_CONTROL_NONE]);
    }
}

fn redirect(cfg: &Cfg, node: usize, target: usize) -> usize {
    cfg.redirect.get(&(node, target)).copied().unwrap_or(target)
}
