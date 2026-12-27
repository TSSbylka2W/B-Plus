use crate::error::BackendError;
use crate::spirv::ctx::{Addr, FuncCtx, Val};
use crate::spirv::opcodes::{
    OP_ACCESS_CHAIN, OP_I_ADD, OP_I_MUL, OP_LOAD, OP_STORE, STORAGE_WORKGROUP,
};
use bpc_typecheck::Ty;

impl FuncCtx<'_> {
    fn append_offset(&mut self, base: Option<u32>, delta: u32) -> u32 {
        base.map_or(delta, |base| self.add_i64(base, delta))
    }

    fn add_i64(&mut self, left: u32, right: u32) -> u32 {
        let ty = self.i64_ty;
        self.result_op(OP_I_ADD, ty, &[left, right])
    }

    pub fn emit_index(
        &mut self,
        dest: u32,
        base: u32,
        index: u32,
        scale: u32,
    ) -> Result<(), BackendError> {
        let address = self.addr_of(base)?;
        let index_val = self.load_var(index)?;
        let index_ty = self.vreg_ty(index)?;
        let index_i64 = self.to_i64(&index_val, &index_ty)?;
        let scale_const = self.const_i64(i64::from(scale));
        let ty = self.i64_ty;
        let delta = self.result_op(OP_I_MUL, ty, &[index_i64, scale_const]);
        match address {
            Addr::Global {
                var,
                elem,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset,
            } => {
                if !scale.is_multiple_of(stride) {
                    return Err(BackendError::new(format!(
                        "SPIR-V index scale {scale} is not a multiple of element stride {stride}"
                    )));
                }
                let byte_offset = Some(self.append_offset(byte_offset, delta));
                self.addr.insert(
                    dest,
                    Addr::Global {
                        var,
                        elem,
                        elem_ty,
                        elem_ptr_ty,
                        stride,
                        byte_offset,
                    },
                );
            }
            Addr::Memory {
                var,
                storage,
                capacity,
                byte_offset,
            } => {
                let byte_offset = Some(self.append_offset(byte_offset, delta));
                self.addr.insert(
                    dest,
                    Addr::Memory {
                        var,
                        storage,
                        capacity,
                        byte_offset,
                    },
                );
            }
        }
        Ok(())
    }

    pub fn emit_offset(&mut self, dest: u32, base: u32, bytes: i64) -> Result<(), BackendError> {
        let address = self.addr_of(base)?;
        match address {
            Addr::Global {
                var,
                elem,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset,
            } => {
                let stride_i64 = i64::from(stride);
                if bytes.checked_rem(stride_i64).unwrap_or(bytes) != 0 {
                    return Err(BackendError::new("unaligned pointer offset in SPIR-V"));
                }
                let byte_offset = self.add_const_bytes(byte_offset, bytes);
                self.addr.insert(
                    dest,
                    Addr::Global {
                        var,
                        elem,
                        elem_ty,
                        elem_ptr_ty,
                        stride,
                        byte_offset,
                    },
                );
            }
            Addr::Memory {
                var,
                storage,
                capacity,
                byte_offset,
            } => {
                let byte_offset = self.add_const_bytes(byte_offset, bytes);
                self.addr.insert(
                    dest,
                    Addr::Memory {
                        var,
                        storage,
                        capacity,
                        byte_offset,
                    },
                );
            }
        }
        Ok(())
    }

    pub fn emit_slot_addr(&mut self, dest: u32, slot: usize) -> Result<(), BackendError> {
        let Some(slot_var) = self.slots.get(slot) else {
            return Err(BackendError::new(format!("missing SPIR-V slot {slot}")));
        };
        self.addr.insert(
            dest,
            Addr::Memory {
                var: slot_var.var,
                storage: STORAGE_WORKGROUP,
                capacity: slot_var.bytes,
                byte_offset: None,
            },
        );
        Ok(())
    }

    pub fn emit_shared_addr(&mut self, dest: u32) -> Result<(), BackendError> {
        let Some(var) = self.shared_var else {
            return Err(BackendError::new("SPIR-V shared memory was not requested"));
        };
        self.addr.insert(
            dest,
            Addr::Memory {
                var,
                storage: STORAGE_WORKGROUP,
                capacity: 16384,
                byte_offset: None,
            },
        );
        Ok(())
    }

    pub fn element_index(
        &mut self,
        byte_offset: Option<u32>,
        stride: u32,
    ) -> Result<u32, BackendError> {
        match byte_offset {
            Some(offset) => self.shift_right_bytes(offset, stride),
            None => Ok(self.const_i64(0)),
        }
    }

    fn global_ptr(&mut self, var: u32, elem_ptr_ty: u32, index: u32) -> u32 {
        let zero = self.const_u32(0);
        self.result_op(OP_ACCESS_CHAIN, elem_ptr_ty, &[var, zero, index])
    }

    pub fn load_global(&mut self, var: u32, elem_ptr_ty: u32, elem_ty: u32, index: u32) -> u32 {
        let ptr = self.global_ptr(var, elem_ptr_ty, index);
        self.result_op(OP_LOAD, elem_ty, &[ptr])
    }

    pub fn store_global(&mut self, var: u32, elem_ptr_ty: u32, index: u32, value: u32) {
        let ptr = self.global_ptr(var, elem_ptr_ty, index);
        self.em.fn_inst(OP_STORE, &[ptr, value]);
    }

    pub fn emit_load(&mut self, dest: u32, address: u32, ty: &Ty) -> Result<(), BackendError> {
        if matches!(ty, Ty::Void) {
            return Ok(());
        }
        let target = self.addr_of(address)?;
        let value = match target {
            Addr::Global {
                var,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset,
                ..
            } => {
                let index = self.element_index(byte_offset, stride)?;
                let loaded = self.load_global(var, elem_ptr_ty, elem_ty, index);
                let typed = self.coerce_loaded(loaded, elem_ty, ty)?;
                Val {
                    id: typed,
                    ty: elem_ty,
                }
            }
            Addr::Memory {
                var,
                storage,
                byte_offset,
                ..
            } => {
                let id = self.load_memory_scalar(var, storage, byte_offset, ty)?;
                Val {
                    id,
                    ty: self.value_ty(ty)?,
                }
            }
        };
        self.store_var(dest, value.id)?;
        Ok(())
    }

    fn coerce_loaded(&mut self, id: u32, storage_ty: u32, ty: &Ty) -> Result<u32, BackendError> {
        let target = self.value_ty(ty)?;
        if matches!(ty, Ty::Bool) {
            return self.bits_u32_to_value(id, ty);
        }
        if storage_ty == target {
            return Ok(id);
        }
        Ok(self.bitcast_same(id, storage_ty, target))
    }

    pub fn coerce_stored(&mut self, id: u32, value_ty: u32, storage_ty: u32) -> u32 {
        self.bitcast_same(id, value_ty, storage_ty)
    }

    pub fn emit_store(
        &mut self,
        address: u32,
        value_idx: u32,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let target = self.addr_of(address)?;
        let value = self.load_var(value_idx)?;
        match target {
            Addr::Global {
                var,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset,
                ..
            } => {
                let index = self.element_index(byte_offset, stride)?;
                let stored = if matches!(ty, Ty::Bool) {
                    self.value_to_u32_bits(value.id, ty)?
                } else {
                    self.coerce_stored(value.id, value.ty, elem_ty)
                };
                self.store_global(var, elem_ptr_ty, index, stored);
            }
            Addr::Memory {
                var,
                storage,
                byte_offset,
                ..
            } => {
                self.store_memory_scalar(var, storage, byte_offset, ty, value.id)?;
            }
        }
        Ok(())
    }
}
