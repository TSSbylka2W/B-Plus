use crate::error::BackendError;
use crate::spirv::ctx::{Addr, FuncCtx};
use crate::spirv::opcodes::*;
use bpc_typecheck::Ty;

impl FuncCtx<'_> {
    pub(crate) fn memory_word_ptr(
        &mut self,
        var: u32,
        storage: u32,
        word_index: u32,
    ) -> u32 {
        let ptr_ty = self.tt.pointer(self.em, storage, self.u32_ty);
        self.result_op(OP_ACCESS_CHAIN, ptr_ty, &[var, word_index])
    }

    pub(crate) fn memory_word_index(&mut self, offset: Option<u32>) -> u32 {
        match offset {
            Some(id) => self.shift_right_const(id, 2).unwrap_or(id),
            None => self.const_i64(0),
        }
    }

    fn shift_right_const(&mut self, value: u32, amount: i64) -> Result<u32, BackendError> {
        let shift = self.const_i64(amount);
        Ok(self.emit_i64_shift(OP_SHIFT_RIGHT_LOGICAL, value, shift))
    }

    fn word_and_shift(&mut self, offset: Option<u32>) -> (u32, u32) {
        let Some(id) = offset else {
            return (self.const_i64(0), self.const_u32(0));
        };
        let two = self.const_i64(2);
        let word = self.emit_i64_shift(OP_SHIFT_RIGHT_LOGICAL, id, two);
        let three = self.const_i64(3);
        let byte_in_word = self.result_op(OP_BITWISE_AND, self.i64_ty, &[id, three]);
        let bits = self.const_i64(3);
        let bit_shift_i64 = self.emit_i64_shift(OP_SHIFT_LEFT_LOGICAL, byte_in_word, bits);
        let bit_shift = self.result_op(OP_U_CONVERT, self.u32_ty, &[bit_shift_i64]);
        (word, bit_shift)
    }

    fn load_word(&mut self, var: u32, storage: u32, offset: Option<u32>) -> u32 {
        let word_index = self.memory_word_index(offset);
        let ptr = self.memory_word_ptr(var, storage, word_index);
        let u32_ty = self.u32_ty;
        self.result_op(OP_LOAD, u32_ty, &[ptr])
    }

    fn load_small(&mut self, var: u32, storage: u32, offset: Option<u32>, width: u32) -> u32 {
        let (word_index, bit_shift) = self.word_and_shift(offset);
        let ptr = self.memory_word_ptr(var, storage, word_index);
        let u32_ty = self.u32_ty;
        let word = self.result_op(OP_LOAD, u32_ty, &[ptr]);
        let shifted = self.emit_u32_shift(OP_SHIFT_RIGHT_LOGICAL, word, bit_shift);
        let mask = self.mask_u32(width);
        let result_ty = self.u32_ty;
        self.result_op(OP_BITWISE_AND, result_ty, &[shifted, mask])
    }

    fn store_word(&mut self, var: u32, storage: u32, offset: Option<u32>, bits: u32) {
        let word_index = self.memory_word_index(offset);
        let ptr = self.memory_word_ptr(var, storage, word_index);
        self.em.fn_inst(OP_STORE, &[ptr, bits]);
    }

    fn store_small(
        &mut self,
        var: u32,
        storage: u32,
        offset: Option<u32>,
        width: u32,
        bits: u32,
    ) {
        let (word_index, bit_shift) = self.word_and_shift(offset);
        let ptr = self.memory_word_ptr(var, storage, word_index);
        let u32_ty = self.u32_ty;
        let word = self.result_op(OP_LOAD, u32_ty, &[ptr]);
        let low_mask = self.mask_u32(width);
        let masked = self.result_op(OP_BITWISE_AND, u32_ty, &[bits, low_mask]);
        let shifted_value = self.emit_u32_shift(OP_SHIFT_LEFT_LOGICAL, masked, bit_shift);
        let shifted_mask = self.emit_u32_shift(OP_SHIFT_LEFT_LOGICAL, low_mask, bit_shift);
        let inverted = self.result_op(OP_NOT, u32_ty, &[shifted_mask]);
        let cleared = self.result_op(OP_BITWISE_AND, u32_ty, &[word, inverted]);
        let merged = self.result_op(OP_BITWISE_OR, u32_ty, &[cleared, shifted_value]);
        self.em.fn_inst(OP_STORE, &[ptr, merged]);
    }

    fn load_wide(&mut self, var: u32, storage: u32, offset: Option<u32>) -> u32 {
        let low = self.load_word(var, storage, offset);
        let i64_ty = self.i64_ty;
        let low_wide = self.result_op(OP_U_CONVERT, i64_ty, &[low]);
        let one = self.const_i64(1);
        let next_offset = self.add_const_bytes(offset, 4);
        let _ = one;
        let high = self.load_word(var, storage, next_offset);
        let high_wide = self.result_op(OP_U_CONVERT, i64_ty, &[high]);
        let thirty_two = self.const_i64(32);
        let shifted = self.emit_i64_shift(OP_SHIFT_LEFT_LOGICAL, high_wide, thirty_two);
        self.result_op(OP_BITWISE_OR, i64_ty, &[low_wide, shifted])
    }

    fn store_wide(&mut self, var: u32, storage: u32, offset: Option<u32>, bits: u32) {
        let u32_ty = self.u32_ty;
        let low = self.result_op(OP_U_CONVERT, u32_ty, &[bits]);
        let thirty_two = self.const_i64(32);
        let high_wide = self.emit_i64_shift(OP_SHIFT_RIGHT_LOGICAL, bits, thirty_two);
        let high = self.result_op(OP_U_CONVERT, u32_ty, &[high_wide]);
        self.store_word(var, storage, offset, low);
        let next_offset = self.add_const_bytes(offset, 4);
        self.store_word(var, storage, next_offset, high);
    }

    pub(crate) fn load_memory_scalar(
        &mut self,
        var: u32,
        storage: u32,
        offset: Option<u32>,
        ty: &Ty,
    ) -> Result<u32, BackendError> {
        let width = Self::scalar_width(ty)?;
        match width {
            1 | 2 => {
                let bits = self.load_small(var, storage, offset, width);
                self.bits_u32_to_value(bits, ty)
            }
            4 => {
                if matches!(ty, Ty::Bool) {
                    let bits = self.load_small(var, storage, offset, 1);
                    return self.bits_u32_to_value(bits, ty);
                }
                let word = self.load_word(var, storage, offset);
                self.bits_u32_to_value(word, ty)
            }
            8 => {
                let bits = self.load_wide(var, storage, offset);
                self.bits_i64_to_value(bits, ty)
            }
            other => Err(BackendError::new(format!(
                "unsupported workgroup scalar width {other} in SPIR-V"
            ))),
        }
    }

    pub(crate) fn store_memory_scalar(
        &mut self,
        var: u32,
        storage: u32,
        offset: Option<u32>,
        ty: &Ty,
        value: u32,
    ) -> Result<(), BackendError> {
        let width = Self::scalar_width(ty)?;
        match width {
            1 | 2 => {
                let bits = self.value_to_u32_bits(value, ty)?;
                self.store_small(var, storage, offset, width, bits);
                Ok(())
            }
            4 => {
                if matches!(ty, Ty::Bool) {
                    let bits = self.value_to_u32_bits(value, ty)?;
                    self.store_small(var, storage, offset, 1, bits);
                    return Ok(());
                }
                let bits = self.value_to_u32_bits(value, ty)?;
                self.store_word(var, storage, offset, bits);
                Ok(())
            }
            8 => {
                let bits = self.value_to_i64_bits(value, ty)?;
                self.store_wide(var, storage, offset, bits);
                Ok(())
            }
            other => Err(BackendError::new(format!(
                "unsupported workgroup scalar width {other} in SPIR-V"
            ))),
        }
    }

    pub(crate) fn clone_offset(&mut self, addr: &Addr, delta: i64) -> Option<(u32, Option<u32>)> {
        match addr {
            Addr::Memory { var, storage, byte_offset, .. } => {
                let offset = self.add_const_bytes(*byte_offset, delta);
                Some((*var, offset))
            }
            Addr::Global { .. } => None,
        }
    }
}
