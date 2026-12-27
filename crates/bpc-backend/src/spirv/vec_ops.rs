use crate::error::BackendError;
use crate::spirv::ctx::{FuncCtx, spv_ty, vector_component};
use crate::spirv::opcodes::{
    OP_BITWISE_AND, OP_COMPOSITE_CONSTRUCT, OP_COMPOSITE_EXTRACT, OP_F_ORD_EQUAL,
    OP_F_ORD_GREATER_THAN, OP_I_ADD, OP_I_EQUAL, OP_I_SUB, OP_LOGICAL_AND, OP_LOGICAL_NOT,
    OP_S_GREATER_THAN, OP_SELECT, OP_SHIFT_RIGHT_LOGICAL, OP_U_CONVERT, OP_U_GREATER_THAN,
    OP_U_LESS_THAN,
};
use bpc_mir::VectorSimdKind;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{Ty, VectorElement};

impl FuncCtx<'_> {
    pub fn emit_vector_compare(
        &mut self,
        dest: u32,
        op: BinaryOp,
        left: u32,
        right: u32,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        if !matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
            return Err(BackendError::new(
                "SPIR-V vector compare supports only equality operators",
            ));
        }
        let Ty::Vector { element, lanes } = ty else {
            return Err(BackendError::new("VectorCompare requires a vector type"));
        };
        let count = u32::from(*lanes);
        let vec_ty = spv_ty(self.tt, self.em, ty)?;
        let comp_ty = vector_component(self.tt, self.em, *element);
        let left_vec = self.load_vec_from_addr(left, vec_ty, *element, count)?;
        let right_vec = self.load_vec_from_addr(right, vec_ty, *element, count)?;
        let cmp_op = if element.is_float() {
            OP_F_ORD_EQUAL
        } else {
            OP_I_EQUAL
        };
        let bool_ty = self.bool_ty;
        let mut all: Option<u32> = None;
        for lane in 0..count {
            let lane_id = self.const_u32(lane);
            let lhs = self.result_op(OP_COMPOSITE_EXTRACT, comp_ty, &[left_vec, lane_id]);
            let rhs = self.result_op(OP_COMPOSITE_EXTRACT, comp_ty, &[right_vec, lane_id]);
            let equal = self.result_op(cmp_op, bool_ty, &[lhs, rhs]);
            all = Some(all.map_or(equal, |previous| {
                self.result_op(OP_LOGICAL_AND, bool_ty, &[previous, equal])
            }));
        }
        let combined = all.ok_or_else(|| BackendError::new("empty vector compare"))?;
        let result = if op == BinaryOp::NotEqual {
            self.result_op(OP_LOGICAL_NOT, bool_ty, &[combined])
        } else {
            combined
        };
        self.store_var(dest, result)
    }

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
        let count = u32::from(*lanes);
        let vec_ty = spv_ty(self.tt, self.em, ty)?;
        let comp_ty = vector_component(self.tt, self.em, *element);
        let left_vec = self.load_vec_from_addr(left, vec_ty, *element, count)?;
        let right_vec = self.load_vec_from_addr(right, vec_ty, *element, count)?;
        let mut parts = Vec::with_capacity(count as usize);
        for lane in 0..count {
            let lane_id = self.const_u32(lane);
            let lhs = self.result_op(OP_COMPOSITE_EXTRACT, comp_ty, &[left_vec, lane_id]);
            let rhs = self.result_op(OP_COMPOSITE_EXTRACT, comp_ty, &[right_vec, lane_id]);
            let value = self.simd_lane(kind, *element, comp_ty, lhs, rhs)?;
            parts.push(value);
        }
        let result = self.result_op(OP_COMPOSITE_CONSTRUCT, vec_ty, &parts);
        self.store_vec_to_addr(dest, result, *element, count)
    }

    fn simd_lane(
        &mut self,
        kind: VectorSimdKind,
        element: VectorElement,
        comp_ty: u32,
        lhs: u32,
        rhs: u32,
    ) -> Result<u32, BackendError> {
        match kind {
            VectorSimdKind::Max => {
                let bool_ty = self.bool_ty;
                let cmp = if element.is_float() {
                    OP_F_ORD_GREATER_THAN
                } else if element.int_kind().is_some_and(|item| item.is_signed()) {
                    OP_S_GREATER_THAN
                } else {
                    OP_U_GREATER_THAN
                };
                let wider = self.result_op(cmp, bool_ty, &[lhs, rhs]);
                Ok(self.result_op(OP_SELECT, comp_ty, &[wider, lhs, rhs]))
            }
            VectorSimdKind::SaturatingAdd | VectorSimdKind::SaturatingSubtract => {
                let u32_ty = self.u32_ty;
                let left = self.result_op(OP_U_CONVERT, u32_ty, &[lhs]);
                let right = self.result_op(OP_U_CONVERT, u32_ty, &[rhs]);
                let result = if kind == VectorSimdKind::SaturatingAdd {
                    let sum = self.result_op(OP_I_ADD, u32_ty, &[left, right]);
                    let max = self.const_u32(255);
                    let over = self.result_op(OP_U_GREATER_THAN, self.bool_ty, &[sum, max]);
                    self.result_op(OP_SELECT, u32_ty, &[over, max, sum])
                } else {
                    let borrow = self.result_op(OP_U_LESS_THAN, self.bool_ty, &[left, right]);
                    let diff = self.result_op(OP_I_SUB, u32_ty, &[left, right]);
                    let zero = self.const_u32(0);
                    self.result_op(OP_SELECT, u32_ty, &[borrow, zero, diff])
                };
                Ok(self.result_op(OP_U_CONVERT, comp_ty, &[result]))
            }
            VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => {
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
    }
}
