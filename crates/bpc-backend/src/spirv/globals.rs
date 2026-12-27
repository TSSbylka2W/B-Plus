use crate::error::BackendError;
use crate::spirv::ctx::{Addr, FuncCtx};
use crate::spirv::opcodes::{
    OP_BITWISE_AND, OP_BITWISE_OR, OP_SHIFT_LEFT_LOGICAL, OP_SHIFT_RIGHT_LOGICAL, OP_U_CONVERT,
    OP_VARIABLE, STORAGE_STORAGE_BUFFER,
};
use bpc_typecheck::IntKind;

impl FuncCtx<'_> {
    pub fn emit_global_addr(&mut self, dest: u32, global: usize) -> Result<(), BackendError> {
        let Some(item) = self.globals.get(global) else {
            return Err(BackendError::new(format!("missing SPIR-V global {global}")));
        };
        let bytes = item.bytes.max(1);
        let words = bytes.saturating_add(3) / 4;
        let length = self.const_u32(words.max(1));
        let array_ty = self.tt.fixed_array(self.em, self.u32_ty, length);
        let ptr_ty = self.tt.pointer(self.em, STORAGE_STORAGE_BUFFER, array_ty);
        let var = self.em.id();
        self.em
            .global_inst(OP_VARIABLE, &[ptr_ty, var, STORAGE_STORAGE_BUFFER]);
        self.interface.push(var);
        self.addr.insert(
            dest,
            Addr::Memory {
                var,
                storage: STORAGE_STORAGE_BUFFER,
                capacity: bytes,
                byte_offset: None,
            },
        );
        Ok(())
    }

    fn raw_unit_type(&mut self, bits: u32) -> Result<u32, BackendError> {
        match bits {
            16 | 32 | 64 => Ok(self.tt.int(self.em, bits, false)),
            other => Err(BackendError::new(format!(
                "unsupported big-endian width {other} in SPIR-V"
            ))),
        }
    }

    fn bswap16(&mut self, id: u32) -> u32 {
        let u32_ty = self.u32_ty;
        let wide = self.result_op(OP_U_CONVERT, u32_ty, &[id]);
        let mask = self.const_u32(0xFF);
        let low = self.result_op(OP_BITWISE_AND, u32_ty, &[wide, mask]);
        let shift = self.const_u32(8);
        let low = self.result_op(OP_SHIFT_LEFT_LOGICAL, u32_ty, &[low, shift]);
        let high = self.result_op(OP_SHIFT_RIGHT_LOGICAL, u32_ty, &[wide, shift]);
        let high = self.result_op(OP_BITWISE_AND, u32_ty, &[high, mask]);
        let joined = self.result_op(OP_BITWISE_OR, u32_ty, &[low, high]);
        let narrow = self.tt.int(self.em, 16, false);
        self.result_op(OP_U_CONVERT, narrow, &[joined])
    }

    fn bswap32(&mut self, id: u32) -> u32 {
        let ty = self.u32_ty;
        let mask8 = self.const_u32(0xFF);
        let mask16 = self.const_u32(0xFF00);
        let s24 = self.const_u32(24);
        let s8 = self.const_u32(8);
        let b0 = self.result_op(OP_BITWISE_AND, ty, &[id, mask8]);
        let b0 = self.result_op(OP_SHIFT_LEFT_LOGICAL, ty, &[b0, s24]);
        let b1 = self.result_op(OP_BITWISE_AND, ty, &[id, mask16]);
        let b1 = self.result_op(OP_SHIFT_LEFT_LOGICAL, ty, &[b1, s8]);
        let b2 = self.result_op(OP_SHIFT_RIGHT_LOGICAL, ty, &[id, s8]);
        let b2 = self.result_op(OP_BITWISE_AND, ty, &[b2, mask16]);
        let b3 = self.result_op(OP_SHIFT_RIGHT_LOGICAL, ty, &[id, s24]);
        let low = self.result_op(OP_BITWISE_OR, ty, &[b0, b1]);
        let high = self.result_op(OP_BITWISE_OR, ty, &[b2, b3]);
        self.result_op(OP_BITWISE_OR, ty, &[low, high])
    }

    fn bswap64(&mut self, id: u32) -> u32 {
        let ty = self.i64_ty;
        let mut out = self.const_i64(0);
        let mut index = 0_u64;
        while index < 8 {
            let mask = self.const_i64((0xFF_u64 << (index * 8)).cast_signed());
            let part = self.result_op(OP_BITWISE_AND, ty, &[id, mask]);
            let right_amount = self.const_u32(u32::try_from(index * 8).unwrap_or(u32::MAX));
            let right = self.result_op(OP_SHIFT_RIGHT_LOGICAL, ty, &[part, right_amount]);
            let left_amount = self.const_u32(u32::try_from((7 - index) * 8).unwrap_or(u32::MAX));
            let placed = self.result_op(OP_SHIFT_LEFT_LOGICAL, ty, &[right, left_amount]);
            out = self.result_op(OP_BITWISE_OR, ty, &[out, placed]);
            index += 1;
        }
        out
    }

    fn swap_bytes(&mut self, id: u32, bits: u32) -> u32 {
        match bits {
            16 => self.bswap16(id),
            32 => self.bswap32(id),
            _ => self.bswap64(id),
        }
    }

    pub fn emit_load_be(
        &mut self,
        dest: u32,
        address: u32,
        kind: IntKind,
    ) -> Result<(), BackendError> {
        let bits = kind.bits();
        let width = bits / 8;
        let target = self.addr_of(address)?;
        let (raw, raw_ty) = self.read_raw(&target, 0, width)?;
        let target_ty = self.raw_unit_type(bits)?;
        let raw = self.bitcast_same(raw, raw_ty, target_ty);
        let swapped = self.swap_bytes(raw, bits);
        self.store_var(dest, swapped)
    }

    pub fn emit_store_be(
        &mut self,
        address: u32,
        value: u32,
        kind: IntKind,
    ) -> Result<(), BackendError> {
        let bits = kind.bits();
        let width = bits / 8;
        let target = self.addr_of(address)?;
        let loaded = self.load_var(value)?;
        let target_ty = self.raw_unit_type(bits)?;
        let raw = self.bitcast_same(loaded.id, loaded.ty, target_ty);
        let swapped = self.swap_bytes(raw, bits);
        self.write_raw(&target, 0, width, swapped, target_ty)
    }
}
