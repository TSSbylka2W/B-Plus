use crate::error::BackendError;
use crate::spirv::ctx::{Addr, BuiltinUsage, FuncCtx};
use crate::spirv::opcodes::{
    OP_BITWISE_AND, OP_BITWISE_OR, OP_I_EQUAL, OP_I_NOT_EQUAL, OP_SELECT, OP_U_CONVERT,
};
use bpc_hir::BuiltinFunction;
use bpc_mir::{MirFunction, MirInstr};
use std::collections::HashMap;
use std::hash::BuildHasher;
pub fn scan_builtin_usage<S: BuildHasher>(
    function: &MirFunction,
    targets: &[Option<bpc_hir::FunctionId>],
    builtins: &HashMap<bpc_hir::FunctionId, BuiltinFunction, S>,
) -> BuiltinUsage {
    let mut usage = BuiltinUsage::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::VectorSimd {
                ty: bpc_typecheck::Ty::Vector { lanes: 32, .. },
                ..
            } = instr
            {
                usage.set(BuiltinUsage::SUBGROUP_LOCAL_ID);
            }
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
                    usage.set(BuiltinUsage::LOCAL_ID);
                    usage.set(BuiltinUsage::WORKGROUP_ID);
                }
                BuiltinFunction::GpuThreadX
                | BuiltinFunction::GpuThreadY
                | BuiltinFunction::GpuThreadZ => usage.set(BuiltinUsage::LOCAL_ID),
                BuiltinFunction::GpuBlockX
                | BuiltinFunction::GpuBlockY
                | BuiltinFunction::GpuBlockZ => usage.set(BuiltinUsage::WORKGROUP_ID),
                BuiltinFunction::GpuGridDimX
                | BuiltinFunction::GpuGridDimY
                | BuiltinFunction::GpuGridDimZ => usage.set(BuiltinUsage::NUM_WORKGROUPS),
                BuiltinFunction::GpuSharedBase => usage.set(BuiltinUsage::SHARED),
                BuiltinFunction::ParallelBatch => {
                    usage.set(BuiltinUsage::LOCAL_ID);
                    usage.set(BuiltinUsage::SUBGROUP_LOCAL_ID);
                }
                _ => {}
            }
        }
    }
    usage
}

impl FuncCtx<'_> {
    fn offset_addr(&mut self, addr: &Addr, delta: Option<u32>) -> Addr {
        match addr.clone() {
            Addr::Global {
                var,
                elem,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset,
            } => Addr::Global {
                var,
                elem,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset: self.merge_offset(byte_offset, delta),
            },
            Addr::Memory {
                var,
                storage,
                capacity,
                byte_offset,
            } => Addr::Memory {
                var,
                storage,
                capacity,
                byte_offset: self.merge_offset(byte_offset, delta),
            },
        }
    }

    fn merge_offset(&mut self, base: Option<u32>, delta: Option<u32>) -> Option<u32> {
        match (base, delta) {
            (None, None) => None,
            (Some(base), None) => Some(base),
            (None, Some(delta)) => Some(delta),
            (Some(base), Some(delta)) => Some(self.emit_add_i64(base, delta)),
        }
    }

    pub fn emit_scan_eq(
        &mut self,
        dest: u32,
        source: u32,
        byte: u32,
        ty: &bpc_typecheck::Ty,
    ) -> Result<(), BackendError> {
        let width = scan_width(ty)?;
        let address = self.addr_of(source)?;
        let byte_ty = self.vreg_ty(byte)?;
        let byte_val = self.load_var(byte)?;
        let byte_wide = self.to_i64(&byte_val, &byte_ty)?;
        let byte32 = self.result_op(OP_U_CONVERT, self.u32_ty, &[byte_wide]);
        let mask_byte = self.const_u32(0xFF);
        let byte32 = self.result_op(OP_BITWISE_AND, self.u32_ty, &[byte32, mask_byte]);
        let i64_ty = self.i64_ty;
        let bool_ty = self.bool_ty;
        let zero64 = self.const_i64(0);
        let mut mask = zero64;
        for lane in 0..width {
            let (raw, raw_ty) =
                self.read_raw(&address, i64::try_from(lane).unwrap_or(i64::MAX), 1)?;
            let raw32 = if raw_ty == self.u32_ty {
                raw
            } else {
                self.result_op(OP_U_CONVERT, self.u32_ty, &[raw])
            };
            let raw32 = self.result_op(OP_BITWISE_AND, self.u32_ty, &[raw32, mask_byte]);
            let equal = self.result_op(OP_I_EQUAL, bool_ty, &[raw32, byte32]);
            let bit = self.const_i64(1_i64 << lane);
            let selected = self.result_op(OP_SELECT, i64_ty, &[equal, bit, zero64]);
            mask = self.result_op(OP_BITWISE_OR, i64_ty, &[mask, selected]);
        }
        self.store_var(dest, mask)
    }

    pub fn emit_shuffle_lut(
        &mut self,
        dest: u32,
        data: u32,
        table: u32,
        ty: &bpc_typecheck::Ty,
    ) -> Result<(), BackendError> {
        let width = scan_width(ty)?;
        let data_addr = self.addr_of(data)?;
        let table_addr = self.addr_of(table)?;
        let dest_addr = self.addr_of(dest)?;
        let bool_ty = self.bool_ty;
        let u32_ty = self.u32_ty;
        for lane in 0..width {
            let (raw, raw_ty) =
                self.read_raw(&data_addr, i64::try_from(lane).unwrap_or(i64::MAX), 1)?;
            let raw32 = if raw_ty == u32_ty {
                raw
            } else {
                self.result_op(OP_U_CONVERT, u32_ty, &[raw])
            };
            let low = self.const_u32(0xF);
            let low = self.result_op(OP_BITWISE_AND, u32_ty, &[raw32, low]);
            let base = self.const_u32(u32::try_from(lane).unwrap_or(u32::MAX) & !0xF);
            let slot = self.result_op(OP_BITWISE_OR, u32_ty, &[base, low]);
            let slot64 = self.result_op(OP_U_CONVERT, self.i64_ty, &[slot]);
            let indexed = self.offset_addr(&table_addr, Some(slot64));
            let (lookup, lookup_ty) = self.read_raw(&indexed, 0, 1)?;
            let high_mask = self.const_u32(0x80);
            let high = self.result_op(OP_BITWISE_AND, u32_ty, &[raw32, high_mask]);
            let zero32 = self.const_u32(0);
            let negative = self.result_op(OP_I_NOT_EQUAL, bool_ty, &[high, zero32]);
            let zero_byte = self.tt.const_int(self.em, lookup_ty, 8, 0);
            let result = self.result_op(OP_SELECT, lookup_ty, &[negative, zero_byte, lookup]);
            self.write_raw(
                &dest_addr,
                i64::try_from(lane).unwrap_or(i64::MAX),
                1,
                result,
                lookup_ty,
            )?;
        }
        Ok(())
    }
}

fn scan_width(ty: &bpc_typecheck::Ty) -> Result<usize, BackendError> {
    match ty.fixed_bytes() {
        Some(16) => Ok(16),
        Some(32) => Ok(32),
        _ => Err(BackendError::new(
            "SPIR-V scanner operation requires 16 or 32 bytes",
        )),
    }
}
