use crate::error::BackendError;
use crate::spirv::ctx::{Addr, FuncCtx, vreg_id};
use bpc_mir::{MirInstr, MirVReg};

pub fn emit_instr(ctx: &mut FuncCtx<'_>, instr: &MirInstr) -> Result<(), BackendError> {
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
