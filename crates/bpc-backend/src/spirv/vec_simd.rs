use crate::error::BackendError;
use crate::spirv::ctx::{FuncCtx, vector_component};
use crate::spirv::opcodes::{
    OP_BITWISE_AND, OP_BITWISE_OR, OP_F_ORD_EQUAL, OP_F_ORD_GREATER_THAN, OP_I_ADD, OP_I_EQUAL,
    OP_I_SUB, OP_S_GREATER_THAN, OP_SELECT, OP_SHIFT_LEFT_LOGICAL, OP_SHIFT_RIGHT_LOGICAL,
    OP_U_CONVERT, OP_U_GREATER_THAN,
};
use bpc_mir::VectorSimdKind;
use bpc_typecheck::{Ty, VectorElement};

impl FuncCtx<'_> {
    pub fn emit_vector_simd(
        &mut self,
        dest: u32,
        kind: VectorSimdKind,
        left: u32,
        right: u32,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Ty::Vector { element, lanes } = ty else {
            return Err(BackendError::new("VectorSimd requires a vector type"));
        };
        if *lanes == 0 {
            return Err(BackendError::new("VectorSimd requires non-empty lanes"));
        }
        match kind {
            VectorSimdKind::Movemask if *lanes == 32 => {
                self.emit_simd_movemask_subgroup(dest, left, *element)
            }
            VectorSimdKind::ReduceMax if *lanes == 32 => {
                self.emit_simd_reduce_max_subgroup(dest, left, *element)
            }
            VectorSimdKind::Movemask => self.emit_simd_movemask(dest, left, *element, *lanes),
            VectorSimdKind::ReduceMax => self.emit_simd_reduce_max(dest, left, *element, *lanes),
            VectorSimdKind::Cmpeq => self.emit_simd_cmpeq(dest, left, right, *element, *lanes),
            _ => self.emit_simd_binary(dest, kind, left, right, *element, *lanes),
        }
    }

    fn emit_simd_binary(
        &mut self,
        dest: u32,
        kind: VectorSimdKind,
        left: u32,
        right: u32,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let comp_ty = vector_component(self.tt, self.em, element);
        for lane in 0..u32::from(lanes) {
            let lhs = self.load_lane_from_addr(left, element, lane)?;
            let rhs = self.load_lane_from_addr(right, element, lane)?;
            let value = match kind {
                VectorSimdKind::Max => self.simd_max_value(element, comp_ty, lhs, rhs),
                VectorSimdKind::SaturatingAdd | VectorSimdKind::SaturatingSubtract => {
                    self.simd_saturate_value(kind, element, comp_ty, lhs, rhs)?
                }
                VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => {
                    self.simd_galois_value(kind, element, comp_ty, lhs, rhs)?
                }
                VectorSimdKind::Cmpeq | VectorSimdKind::Movemask | VectorSimdKind::ReduceMax => {
                    return Err(BackendError::new("unexpected SPIR-V simd kind"));
                }
            };
            self.store_lane_to_addr(dest, element, lane, value)?;
        }
        Ok(())
    }

    fn emit_simd_cmpeq(
        &mut self,
        dest: u32,
        left: u32,
        right: u32,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let comp_ty = vector_component(self.tt, self.em, element);
        let bits = u32::try_from(element.size().saturating_mul(8))
            .map_err(|_| BackendError::new("vector lane width"))?;
        let int_ty = self.tt.int(self.em, bits, false);
        let mask_bits = if bits >= 64 {
            u64::MAX
        } else {
            (1_u64 << bits) - 1
        };
        let mask_int = self.tt.const_int(self.em, int_ty, bits, mask_bits);
        let mask_value = self.bitcast_same(mask_int, int_ty, comp_ty);
        let zero_int = self.tt.const_int(self.em, int_ty, bits, 0);
        let zero_value = self.bitcast_same(zero_int, int_ty, comp_ty);
        let bool_ty = self.bool_ty;
        let compare = if element.is_float() {
            OP_F_ORD_EQUAL
        } else {
            OP_I_EQUAL
        };
        for lane in 0..u32::from(lanes) {
            let lhs = self.load_lane_from_addr(left, element, lane)?;
            let rhs = self.load_lane_from_addr(right, element, lane)?;
            let equal = self.result_op(compare, bool_ty, &[lhs, rhs]);
            let value = self.result_op(OP_SELECT, comp_ty, &[equal, mask_value, zero_value]);
            self.store_lane_to_addr(dest, element, lane, value)?;
        }
        Ok(())
    }

    fn emit_simd_movemask(
        &mut self,
        dest: u32,
        left: u32,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let comp_ty = vector_component(self.tt, self.em, element);
        let bits = u32::try_from(element.size().saturating_mul(8))
            .map_err(|_| BackendError::new("vector lane width"))?;
        let unsigned_ty = self.tt.int(self.em, bits, false);
        let wide_ty = self.tt.int(self.em, 64, false);
        let mut mask = self.tt.const_int(self.em, wide_ty, 64, 0);
        for lane in 0..u64::from(lanes).min(64) {
            let lane32 = u32::try_from(lane)
                .map_err(|_| BackendError::new("SPIR-V movemask lane overflow"))?;
            let value = self.load_lane_from_addr(left, element, lane32)?;
            let raw = self.bitcast_same(value, comp_ty, unsigned_ty);
            let wide = if bits == 64 {
                raw
            } else {
                let wide_ty = self.tt.int(self.em, 64, false);
                self.result_op(OP_U_CONVERT, wide_ty, &[raw])
            };
            let wide_ty = self.tt.int(self.em, 64, false);
            let shift = self.tt.const_int(self.em, wide_ty, 64, u64::from(bits - 1));
            let shifted = self.result_op(OP_SHIFT_RIGHT_LOGICAL, wide_ty, &[wide, shift]);
            let one = self.tt.const_int(self.em, wide_ty, 64, 1);
            let bit = self.result_op(OP_BITWISE_AND, wide_ty, &[shifted, one]);
            let placed = if lane > 0 {
                let amount = self.tt.const_int(self.em, wide_ty, 64, lane);
                self.result_op(OP_SHIFT_LEFT_LOGICAL, wide_ty, &[bit, amount])
            } else {
                bit
            };
            mask = self.result_op(OP_BITWISE_OR, wide_ty, &[mask, placed]);
        }
        let i64_ty = self.i64_ty;
        let signed = self.bitcast_same(mask, wide_ty, i64_ty);
        self.store_var(dest, signed)
    }

    fn emit_simd_reduce_max(
        &mut self,
        dest: u32,
        left: u32,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let comp_ty = vector_component(self.tt, self.em, element);
        let mut best = self.load_lane_from_addr(left, element, 0)?;
        for lane in 1..u32::from(lanes) {
            let current = self.load_lane_from_addr(left, element, lane)?;
            best = self.simd_max_value(element, comp_ty, best, current);
        }
        self.store_var(dest, best)
    }

    pub(super) fn simd_max_value(
        &mut self,
        element: VectorElement,
        comp_ty: u32,
        lhs: u32,
        rhs: u32,
    ) -> u32 {
        let bool_ty = self.bool_ty;
        let compare = if element.is_float() {
            OP_F_ORD_GREATER_THAN
        } else if element.int_kind().is_some_and(|item| item.is_signed()) {
            OP_S_GREATER_THAN
        } else {
            OP_U_GREATER_THAN
        };
        let wider = self.result_op(compare, bool_ty, &[rhs, lhs]);
        self.result_op(OP_SELECT, comp_ty, &[wider, rhs, lhs])
    }

    fn simd_galois_value(
        &mut self,
        kind: VectorSimdKind,
        element: VectorElement,
        comp_ty: u32,
        lhs: u32,
        rhs: u32,
    ) -> Result<u32, BackendError> {
        let bits = match element {
            VectorElement::Int(item) => item.bits(),
            _ => 0,
        };
        if bits != 32 {
            return Err(BackendError::new(
                "SPIR-V Galois vector add requires 32-bit integer lanes",
            ));
        }
        let opcode = if kind == VectorSimdKind::GaloisAdd {
            OP_I_ADD
        } else {
            OP_I_SUB
        };
        let raw = self.result_op(opcode, comp_ty, &[lhs, rhs]);
        let low_mask = self.tt.const_int(self.em, comp_ty, 32, 0x7FFF_FFFF);
        let low = self.result_op(OP_BITWISE_AND, comp_ty, &[raw, low_mask]);
        let shift = self.tt.const_int(self.em, comp_ty, 32, 31);
        let high = self.result_op(OP_SHIFT_RIGHT_LOGICAL, comp_ty, &[raw, shift]);
        Ok(self.result_op(OP_I_ADD, comp_ty, &[low, high]))
    }
}
