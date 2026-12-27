use crate::error::BackendError;
use crate::spirv::ctx::{Addr, FuncCtx, IndexVal, Val, byte_size};
use crate::spirv::opcodes::*;
use bpc_typecheck::{IntKind, Ty, VectorElement};

impl<'a> FuncCtx<'a> {
    pub(crate) fn emit_index(
        &mut self,
        dest: u32,
        base: u32,
        index: u32,
        scale: u32,
    ) -> Result<(), BackendError> {
        let address = self.addr_of(base)?;
        let index_val = self.load_var(index)?;
        let mir_ty = self.vreg_ty(index)?;
        if !matches!(mir_ty, Ty::Int(_)) {
            return Err(BackendError::new("SPIR-V index is not an integer"));
        }
        match address {
            Addr::Global { var, elem, elem_ty, elem_ptr_ty, stride, index: existing } => {
                if existing.is_some() {
                    return Err(BackendError::new("chained MIR indexing is unsupported in SPIR-V"));
                }
                if scale != stride {
                    return Err(BackendError::new(format!(
                        "SPIR-V index scale {scale} does not match element stride {stride}"
                    )));
                }
                let item = IndexVal { id: index_val.id, mir: mir_ty };
                self.addr.insert(
                    dest,
                    Addr::Global {
                        var,
                        elem,
                        elem_ty,
                        elem_ptr_ty,
                        stride,
                        index: Some(item),
                    },
                );
                Ok(())
            }
            Addr::Slot { .. } => Err(BackendError::new(
                "indexing a workgroup slot pointer is unsupported in SPIR-V",
            )),
        }
    }

    pub(crate) fn emit_offset(
        &mut self,
        dest: u32,
        base: u32,
        bytes: i64,
    ) -> Result<(), BackendError> {
        let address = self.addr_of(base)?;
        match address {
            Addr::Global { var, elem, elem_ty, elem_ptr_ty, stride, index } => {
                let stride_i64 = i64::from(stride);
                if bytes % stride_i64 != 0 {
                    return Err(BackendError::new("unaligned pointer offset in SPIR-V"));
                }
                let delta = bytes / stride_i64;
                let index = self.offset_index(index, delta)?;
                self.addr.insert(
                    dest,
                    Addr::Global { var, elem, elem_ty, elem_ptr_ty, stride, index: Some(index) },
                );
                Ok(())
            }
            Addr::Slot { .. } => Err(BackendError::new(
                "offsetting a workgroup slot pointer is unsupported in SPIR-V",
            )),
        }
    }

    fn offset_index(
        &mut self,
        index: Option<IndexVal>,
        delta: i64,
    ) -> Result<IndexVal, BackendError> {
        if delta == 0 {
            if let Some(existing) = index {
                return Ok(existing);
            }
        }
        if let Some(existing) = index {
            let Ty::Int(kind) = existing.mir else {
                return Err(BackendError::new("pointer offset requires an integer index"));
            };
            let ty = self.tt.int(self.em, kind.bits(), kind.is_signed());
            let bits = mask_bits(delta as u64, kind.bits());
            let constant = self.tt.const_int(self.em, ty, kind.bits(), bits);
            let id = self.result_op(OP_I_ADD, ty, &[existing.id, constant]);
            Ok(IndexVal { id, mir: existing.mir })
        } else {
            let kind = if delta < 0 { IntKind::I64 } else { IntKind::U32 };
            let ty = self.tt.int(self.em, kind.bits(), kind.is_signed());
            let bits = mask_bits(delta as u64, kind.bits());
            let id = self.tt.const_int(self.em, ty, kind.bits(), bits);
            Ok(IndexVal { id, mir: Ty::Int(kind) })
        }
    }

    pub(crate) fn emit_slot_addr(&mut self, dest: u32, slot: usize) -> Result<(), BackendError> {
        let Some(slot_var) = self.slots.get(slot) else {
            return Err(BackendError::new(format!("missing SPIR-V slot {slot}")));
        };
        self.addr.insert(
            dest,
            Addr::Slot { var: slot_var.var, bytes: slot_var.bytes },
        );
        Ok(())
    }

    fn access_chain(&mut self, var: u32, ptr_ty: u32, index: u32) -> u32 {
        let zero = self.tt.const_u32(self.em, 0);
        self.result_op(OP_ACCESS_CHAIN, ptr_ty, &[var, zero, index])
    }

    fn load_global(&mut self, var: u32, elem_ty: u32, elem_ptr_ty: u32, index: u32) -> Verr {
        let ptr = self.access_chain(var, elem_ptr_ty, index);
        Ok(Val { id: self.result_op(OP_LOAD, elem_ty, &[ptr]), ty: elem_ty })
    }

    fn store_global(
        &mut self,
        var: u32,
        elem_ptr_ty: u32,
        index: u32,
        value: u32,
    ) {
        let ptr = self.access_chain(var, elem_ptr_ty, index);
        self.em.fn_inst(OP_STORE, &[ptr, value]);
    }

    pub(crate) fn emit_load(&mut self, dest: u32, address: u32, ty: &Ty) -> Result<(), BackendError> {
        if matches!(ty, Ty::Void) {
            return Ok(());
        }
        let target = self.addr_of(address)?;
        let value = match target {
            Addr::Global { var, elem_ty, elem_ptr_ty, index, .. } => {
                let index_id = self.index_id(index)?;
                self.load_global(var, elem_ty, elem_ptr_ty, index_id)?
            }
            Addr::Slot { var, .. } => self.load_slot_scalar(var, ty)?,
        };
        self.store_var(dest, value.id)?;
        Ok(())
    }

    fn load_slot_scalar(&mut self, var: u32, ty: &Ty) -> Result<Val, BackendError> {
        let target_ty = crate::spirv::ctx::spv_ty(self.tt, self.em, ty)?;
        if byte_size(ty)? != 4 {
            return Err(BackendError::new("only 32-bit scalars are supported in workgroup slots"));
        }
        let ptr = self.slot_word_ptr(var, 0);
        let res_type = if target_ty == self.u32_ty { self.u32_ty } else { self.u32_ty };
        let word = self.result_op(OP_LOAD, res_type, &[ptr]);
        if target_ty == self.u32_ty {
            return Ok(Val { id: word, ty: target_ty });
        }
        let id = self.result_op(OP_BITCAST, target_ty, &[word]);
        Ok(Val { id, ty: target_ty })
    }

    pub(crate) fn emit_store(&mut self, address: u32, value_idx: u32, ty: &Ty) -> Result<(), BackendError> {
        let target = self.addr_of(address)?;
        let value = self.load_var(value_idx)?;
        match target {
            Addr::Global { var, elem_ptr_ty, index, .. } => {
                let index_id = self.index_id(index)?;
                self.store_global(var, elem_ptr_ty, index_id, value.id);
            }
            Addr::Slot { var, .. } => {
                if byte_size(ty)? != 4 {
                    return Err(BackendError::new(
                        "only 32-bit scalars are supported in workgroup slots",
                    ));
                }
                let word = if value.ty == self.u32_ty {
                    value.id
                } else {
                    self.result_op(OP_BITCAST, self.u32_ty, &[value.id])
                };
                let u32_ptr = self.tt.pointer(self.em, STORAGE_WORKGROUP, self.u32_ty);
                let zero = self.tt.const_u32(self.em, 0);
                let ptr = self.result_op(OP_ACCESS_CHAIN, u32_ptr, &[var, zero]);
                self.em.fn_inst(OP_STORE, &[ptr, word]);
            }
        }
        Ok(())
    }

    fn index_id(&mut self, index: Option<IndexVal>) -> Result<u32, BackendError> {
        if let Some(item) = index {
            return Ok(item.id);
        }
        let zero = self.tt.const_u32(self.em, 0);
        Ok(zero)
    }

    pub(crate) fn slot_word_ptr(&mut self, var: u32, lane: u32) -> u32 {
        let u32_ptr = self.tt.pointer(self.em, STORAGE_WORKGROUP, self.u32_ty);
        let lane_id = self.tt.const_u32(self.em, lane);
        self.result_op(OP_ACCESS_CHAIN, u32_ptr, &[var, lane_id])
    }

    pub(crate) fn load_vec_from_addr(
        &mut self,
        address: u32,
        vec_ty: u32,
        comp_ty: u32,
        lanes: u32,
    ) -> Result<u32, BackendError> {
        let target = self.addr_of(address)?;
        match target {
            Addr::Global { var, elem_ty, elem_ptr_ty, index, .. } => {
                let index_id = self.index_id(index)?;
                let ptr = self.access_chain(var, elem_ptr_ty, index_id);
                if elem_ty != vec_ty {
                    return Err(BackendError::new("vector load type mismatch in SPIR-V"));
                }
                Ok(self.result_op(OP_LOAD, vec_ty, &[ptr]))
            }
            Addr::Slot { var, bytes, .. } => {
                if lanes != 4 || bytes < 16 || byte_size(&Ty::F32)? != 4 {
                    return Err(BackendError::new("unsupported workgroup vector width in SPIR-V"));
                }
                let mut parts = Vec::with_capacity(4);
                for lane in 0..4 {
                    let ptr = self.slot_word_ptr(var, lane);
                    let word = self.result_op(OP_LOAD, self.u32_ty, &[ptr]);
                    let value = if comp_ty == self.u32_ty {
                        word
                    } else {
                        self.result_op(OP_BITCAST, comp_ty, &[word])
                    };
                    parts.push(value);
                }
                let id = self.result_op(OP_COMPOSITE_CONSTRUCT, vec_ty, &parts);
                Ok(id)
            }
        }
    }

    pub(crate) fn store_vec_to_addr(
        &mut self,
        address: u32,
        vec_id: u32,
        comp_ty: u32,
        lanes: u32,
        vec_ty: u32,
    ) -> Result<(), BackendError> {
        let target = self.addr_of(address)?;
        match target {
            Addr::Global { var, elem_ptr_ty, index, .. } => {
                let index_id = self.index_id(index)?;
                self.store_global(var, elem_ptr_ty, index_id, vec_id);
            }
            Addr::Slot { var, bytes, .. } => {
                if lanes != 4 || bytes < 16 {
                    return Err(BackendError::new("unsupported workgroup vector store in SPIR-V"));
                }
                self.store_vec_to_addr_slot(var, vec_id, comp_ty, lanes)?;
            }
        }
        let _ = vec_ty;
        Ok(())
    }

    pub(crate) fn emit_mem_copy(
        &mut self,
        dest: u32,
        source: u32,
        bytes: u64,
    ) -> Result<(), BackendError> {
        let dest_addr = self.addr_of(dest)?;
        let source_addr = self.addr_of(source)?;
        match (dest_addr, source_addr) {
            (
                Addr::Slot { var: dest_var, .. },
                Addr::Global { var, elem, elem_ty, elem_ptr_ty, index, .. },
            ) => {
                let count = slot_words(bytes)?;
                if count != 4 || byte_size(&elem)? != 16 {
                    return Err(BackendError::new("unsupported global-to-slot copy size in SPIR-V"));
                }
                let index_id = self.index_id(index)?;
                let ptr = self.access_chain(var, elem_ptr_ty, index_id);
                let vec_id = self.result_op(OP_LOAD, elem_ty, &[ptr]);
                let comp = vector_comp_ty(self, &elem)?;
                self.store_vec_to_addr_slot(dest_var, vec_id, comp, 4)?;
                Ok(())
            }
            (
                Addr::Global { var, elem, elem_ty, elem_ptr_ty, index, .. },
                Addr::Slot { var: source_var, .. },
            ) => {
                let count = slot_words(bytes)?;
                if count != 4 || byte_size(&elem)? != 16 {
                    return Err(BackendError::new("unsupported slot-to-global copy size in SPIR-V"));
                }
                let comp = vector_comp_ty(self, &elem)?;
                let vec_id = self.load_vec_from_slot(source_var, elem_ty, comp, 4)?;
                let index_id = self.index_id(index)?;
                self.store_global(var, elem_ptr_ty, index_id, vec_id);
                Ok(())
            }
            (
                Addr::Global { var: dv, elem_ty: de, elem_ptr_ty: dp, index: di, .. },
                Addr::Global { var: sv, elem_ptr_ty: sp, index: si, .. },
            ) => {
                let src_idx = self.index_id(si)?;
                let src_ptr = self.access_chain(sv, sp, src_idx);
                let loaded = self.result_op(OP_LOAD, de, &[src_ptr]);
                let dst_idx = self.index_id(di)?;
                self.store_global(dv, dp, dst_idx, loaded);
                Ok(())
            }
            _ => Err(BackendError::new("unsupported MemCopy storage combination in SPIR-V")),
        }
    }

    fn store_vec_to_addr_slot(
        &mut self,
        var: u32,
        vec_id: u32,
        comp_ty: u32,
        lanes: u32,
    ) -> Result<(), BackendError> {
        for lane in 0..lanes {
            let lane_id = self.tt.const_u32(self.em, lane);
            let part = self.result_op(OP_COMPOSITE_EXTRACT, comp_ty, &[vec_id, lane_id]);
            let word = if comp_ty == self.u32_ty {
                part
            } else {
                self.result_op(OP_BITCAST, self.u32_ty, &[part])
            };
            let ptr = self.slot_word_ptr(var, lane);
            self.em.fn_inst(OP_STORE, &[ptr, word]);
        }
        Ok(())
    }

    fn load_vec_from_slot(
        &mut self,
        var: u32,
        vec_ty: u32,
        comp_ty: u32,
        lanes: u32,
    ) -> Result<u32, BackendError> {
        let mut parts = Vec::new();
        for lane in 0..lanes {
            let ptr = self.slot_word_ptr(var, lane);
            let word = self.result_op(OP_LOAD, self.u32_ty, &[ptr]);
            let value = if comp_ty == self.u32_ty {
                word
            } else {
                self.result_op(OP_BITCAST, comp_ty, &[word])
            };
            parts.push(value);
        }
        Ok(self.result_op(OP_COMPOSITE_CONSTRUCT, vec_ty, &parts))
    }

    pub(crate) fn emit_zero(&mut self, address: u32, bytes: u64) -> Result<(), BackendError> {
        let target = self.addr_of(address)?;
        let count = slot_words(bytes)?;
        if count > 64 {
            return Err(BackendError::new("Zero request is too large for SPIR-V lowering"));
        }
        let zero = self.tt.const_u32(self.em, 0);
        match target {
            Addr::Slot { var, .. } => {
                for lane in 0..count {
                    let ptr = self.slot_word_ptr(var, lane);
                    self.em.fn_inst(OP_STORE, &[ptr, zero]);
                }
            }
            Addr::Global { var, elem_ptr_ty, index, .. } => {
                let base_index = self.index_id(index)?;
                for offset in 0..count {
                    let delta = self.tt.const_u32(self.em, offset);
                    let idx = self.result_op(OP_I_ADD, self.u32_ty, &[base_index, delta]);
                    self.store_global(var, elem_ptr_ty, idx, zero);
                }
            }
        }
        Ok(())
    }
}

type Verr = Result<Val, BackendError>;

fn mask_bits(value: u64, bits: u32) -> u64 {
    if bits >= 64 {
        value
    } else {
        value & ((1_u64 << bits) - 1)
    }
}

fn slot_words(bytes: u64) -> Result<u32, BackendError> {
    let count = u32::try_from(bytes / 4)
        .map_err(|_| BackendError::new("copy size overflow in SPIR-V"))?;
    if bytes % 4 != 0 {
        return Err(BackendError::new("unaligned copy size in SPIR-V"));
    }
    Ok(count)
}

fn vector_comp_ty(ctx: &mut FuncCtx<'_>, ty: &Ty) -> Result<u32, BackendError> {
    let Ty::Vector { element, .. } = ty else {
        return Err(BackendError::new("expected vector type in SPIR-V memory copy"));
    };
    match element {
        VectorElement::F32 => Ok(ctx.tt.float(ctx.em, 32)),
        VectorElement::F64 => Ok(ctx.tt.float(ctx.em, 64)),
        VectorElement::Int(kind) => Ok(ctx.tt.int(ctx.em, kind.bits(), kind.is_signed())),
    }
}


