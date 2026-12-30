use crate::error::BackendError;
use crate::spirv::ctx::FuncCtx;
use crate::spirv::opcodes::{
    OP_BITWISE_AND, OP_BITWISE_XOR, OP_I_ADD, OP_I_SUB, OP_S_CONVERT, OP_S_GREATER_THAN,
    OP_S_LESS_THAN, OP_SELECT, OP_U_CONVERT, OP_U_GREATER_THAN, OP_U_LESS_THAN,
};
use bpc_mir::VectorSimdKind;
use bpc_typecheck::VectorElement;

impl FuncCtx<'_> {
    pub fn simd_saturate_value(
        &mut self,
        kind: VectorSimdKind,
        element: VectorElement,
        comp_ty: u32,
        lhs: u32,
        rhs: u32,
    ) -> Result<u32, BackendError> {
        let VectorElement::Int(int_kind) = element else {
            return Err(BackendError::new(
                "SPIR-V saturating simd requires integer lanes",
            ));
        };
        let bits = int_kind.bits();
        let signed = int_kind.is_signed();
        let add = kind == VectorSimdKind::SaturatingAdd;
        if bits == 64 {
            let value = if signed {
                self.saturate_signed_64(add, comp_ty, lhs, rhs)
            } else {
                self.saturate_unsigned_64(add, comp_ty, lhs, rhs)
            };
            return Ok(value);
        }
        let value = if signed {
            self.saturate_signed_narrow(bits, add, lhs, rhs)
        } else {
            self.saturate_unsigned_narrow(bits, add, lhs, rhs)
        };
        Ok(self.truncate_to_component(value, bits, comp_ty))
    }

    fn saturate_signed_narrow(&mut self, bits: u32, add: bool, lhs: u32, rhs: u32) -> u32 {
        let i64_ty = self.i64_ty;
        let left = self.result_op(OP_S_CONVERT, i64_ty, &[lhs]);
        let right = self.result_op(OP_S_CONVERT, i64_ty, &[rhs]);
        let opcode = if add { OP_I_ADD } else { OP_I_SUB };
        let raw = self.result_op(opcode, i64_ty, &[left, right]);
        let min_value = (-(1_i64 << (bits - 1))).cast_unsigned();
        let max_value = ((1_i64 << (bits - 1)) - 1).cast_unsigned();
        let max_id = self.tt.const_int(self.em, i64_ty, 64, max_value);
        let min_id = self.tt.const_int(self.em, i64_ty, 64, min_value);
        let bool_ty = self.bool_ty;
        let high = self.result_op(OP_S_GREATER_THAN, bool_ty, &[raw, max_id]);
        let first = self.result_op(OP_SELECT, i64_ty, &[high, max_id, raw]);
        let low = self.result_op(OP_S_LESS_THAN, bool_ty, &[first, min_id]);
        self.result_op(OP_SELECT, i64_ty, &[low, min_id, first])
    }

    fn saturate_unsigned_narrow(&mut self, bits: u32, add: bool, lhs: u32, rhs: u32) -> u32 {
        let wide_ty = self.tt.int(self.em, 64, false);
        let left = self.result_op(OP_U_CONVERT, wide_ty, &[lhs]);
        let right = self.result_op(OP_U_CONVERT, wide_ty, &[rhs]);
        let bool_ty = self.bool_ty;
        if add {
            let raw = self.result_op(OP_I_ADD, wide_ty, &[left, right]);
            let max_id = self.tt.const_int(self.em, wide_ty, 64, (1_u64 << bits) - 1);
            let over = self.result_op(OP_U_GREATER_THAN, bool_ty, &[raw, max_id]);
            self.result_op(OP_SELECT, wide_ty, &[over, max_id, raw])
        } else {
            let diff = self.result_op(OP_I_SUB, wide_ty, &[left, right]);
            let under = self.result_op(OP_U_LESS_THAN, bool_ty, &[left, right]);
            let zero = self.tt.const_int(self.em, wide_ty, 64, 0);
            self.result_op(OP_SELECT, wide_ty, &[under, zero, diff])
        }
    }

    fn saturate_unsigned_64(&mut self, add: bool, comp_ty: u32, lhs: u32, rhs: u32) -> u32 {
        let bool_ty = self.bool_ty;
        if add {
            let raw = self.result_op(OP_I_ADD, comp_ty, &[lhs, rhs]);
            let over = self.result_op(OP_U_LESS_THAN, bool_ty, &[raw, lhs]);
            let max_id = self.tt.const_int(self.em, comp_ty, 64, u64::MAX);
            return self.result_op(OP_SELECT, comp_ty, &[over, max_id, raw]);
        }
        let raw = self.result_op(OP_I_SUB, comp_ty, &[lhs, rhs]);
        let under = self.result_op(OP_U_LESS_THAN, bool_ty, &[lhs, rhs]);
        let zero = self.tt.const_int(self.em, comp_ty, 64, 0);
        self.result_op(OP_SELECT, comp_ty, &[under, zero, raw])
    }

    fn saturate_signed_64(&mut self, add: bool, comp_ty: u32, lhs: u32, rhs: u32) -> u32 {
        let bool_ty = self.bool_ty;
        let opcode = if add { OP_I_ADD } else { OP_I_SUB };
        let raw = self.result_op(opcode, comp_ty, &[lhs, rhs]);
        let mixed = if add {
            let first = self.result_op(OP_BITWISE_XOR, comp_ty, &[lhs, raw]);
            let second = self.result_op(OP_BITWISE_XOR, comp_ty, &[rhs, raw]);
            let args = [first, second];
            self.result_op(OP_BITWISE_AND, comp_ty, &args)
        } else {
            let first = self.result_op(OP_BITWISE_XOR, comp_ty, &[lhs, rhs]);
            let second = self.result_op(OP_BITWISE_XOR, comp_ty, &[lhs, raw]);
            let args = [first, second];
            self.result_op(OP_BITWISE_AND, comp_ty, &args)
        };
        let zero = self.tt.const_int(self.em, comp_ty, 64, 0);
        let over = self.result_op(OP_S_LESS_THAN, bool_ty, &[mixed, zero]);
        let negative = self.result_op(OP_S_LESS_THAN, bool_ty, &[lhs, zero]);
        let min_id = self
            .tt
            .const_int(self.em, comp_ty, 64, 0x8000_0000_0000_0000);
        let max_id = self
            .tt
            .const_int(self.em, comp_ty, 64, 0x7FFF_FFFF_FFFF_FFFF);
        let saturated = self.result_op(OP_SELECT, comp_ty, &[negative, min_id, max_id]);
        self.result_op(OP_SELECT, comp_ty, &[over, saturated, raw])
    }

    fn truncate_to_component(&mut self, source: u32, bits: u32, comp_ty: u32) -> u32 {
        let unsigned = self.tt.int(self.em, bits, false);
        let converted = self.result_op(OP_U_CONVERT, unsigned, &[source]);
        self.bitcast_same(converted, unsigned, comp_ty)
    }
}
