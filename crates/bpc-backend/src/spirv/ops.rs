use crate::error::BackendError;
use crate::spirv::ctx::{FuncCtx, spv_ty};
use crate::spirv::opcodes::{
    GLSL_FMA, OP_BITWISE_AND, OP_CONVERT_F_TO_S, OP_CONVERT_F_TO_U, OP_CONVERT_S_TO_F,
    OP_CONVERT_U_TO_F, OP_F_CONVERT, OP_F_NEGATE, OP_I_ADD, OP_I_MUL, OP_I_NOT_EQUAL,
    OP_LOGICAL_NOT, OP_NOT, OP_S_CONVERT, OP_S_NEGATE, OP_SELECT, OP_SHIFT_RIGHT_LOGICAL,
    OP_U_CONVERT,
};
use crate::spirv::ops_table::{binary_opcode, int_width, is_float_ty, mask, vector_opcode};
use bpc_mir::MirConst;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;

impl FuncCtx<'_> {
    pub fn emit_const(&mut self, dest: u32, value: &MirConst) -> Result<(), BackendError> {
        let ty = self.vreg_ty(dest)?;
        if matches!(ty, Ty::Void) {
            return Ok(());
        }
        let id = match value {
            MirConst::Int(bits) => {
                let Ty::Int(kind) = ty else {
                    return Err(BackendError::new(
                        "integer constant for non-integer MIR vreg",
                    ));
                };
                let ty_id = self.tt.int(self.em, kind.bits(), kind.is_signed());
                let masked = mask(*bits, kind.bits());
                self.tt.const_int(self.em, ty_id, kind.bits(), masked)
            }
            MirConst::Float(text) => self.float_const(&ty, text)?,
            MirConst::Null => {
                let ty_id = spv_ty(self.tt, self.em, &ty)?;
                self.tt.const_null(self.em, ty_id)
            }
            _ => {
                return Err(BackendError::new(format!(
                    "unsupported MIR constant `{value:?}` in SPIR-V"
                )));
            }
        };
        self.store_var(dest, id)
    }

    fn float_const(&mut self, ty: &Ty, text: &str) -> Result<u32, BackendError> {
        match ty {
            Ty::F32 => {
                let value = text
                    .parse::<f32>()
                    .map_err(|_| BackendError::new(format!("invalid f32 constant `{text}`")))?;
                Ok(self.tt.const_f32(self.em, value.to_bits()))
            }
            Ty::F64 => {
                let value = text
                    .parse::<f64>()
                    .map_err(|_| BackendError::new(format!("invalid f64 constant `{text}`")))?;
                Ok(self.tt.const_f64(self.em, value.to_bits()))
            }
            _ => Err(BackendError::new(
                "floating constant for non-float MIR vreg",
            )),
        }
    }

    pub fn emit_binary(
        &mut self,
        dest: u32,
        op: BinaryOp,
        left: u32,
        right: u32,
    ) -> Result<(), BackendError> {
        if let Some(plan) = self.fma.op(bpc_mir::MirVReg::new(dest as usize)) {
            let to_reg = |value: usize| -> Result<u32, BackendError> {
                u32::try_from(value)
                    .map_err(|_| BackendError::new("fused multiply-add register overflow"))
            };
            let a_reg = to_reg(plan.a)?;
            let b_reg = to_reg(plan.b)?;
            let c_reg = to_reg(plan.c)?;
            let mut a = self.load_var(a_reg)?;
            let b = self.load_var(b_reg)?;
            let mut c = self.load_var(c_reg)?;
            let f32_ty = self.f32_ty;
            if plan.neg_a {
                a.id = self.result_op(OP_F_NEGATE, f32_ty, &[a.id]);
            }
            if plan.neg_c {
                c.id = self.result_op(OP_F_NEGATE, f32_ty, &[c.id]);
            }
            let glsl = self.tt.glsl(self.em);
            let fused = self
                .tt
                .ext_inst(self.em, f32_ty, glsl, GLSL_FMA, &[a.id, b.id, c.id]);
            return self.store_var(dest, fused);
        }
        let left_ty = self.vreg_ty(left)?;
        let left_val = self.load_var(left)?;
        let right_val = self.load_var(right)?;
        let (opcode, result_ty) = binary_opcode(&left_ty, op, self)?;
        let id = self.result_op(opcode, result_ty, &[left_val.id, right_val.id]);
        self.store_var(dest, id)
    }

    pub fn emit_mul_high(
        &mut self,
        dest: u32,
        left: u32,
        right: u32,
    ) -> Result<(), BackendError> {
        let u64_ty = self.tt.int(self.em, 64, false);
        let left_val = self.load_var(left)?;
        let right_val = self.load_var(right)?;
        let a = self.bitcast_same(left_val.id, left_val.ty, u64_ty);
        let b = self.bitcast_same(right_val.id, right_val.ty, u64_ty);
        let mask = self.tt.const_int(self.em, u64_ty, 64, 0xFFFF_FFFF);
        let shift = self.tt.const_int(self.em, u64_ty, 64, 32);
        let a_lo = self.result_op(OP_BITWISE_AND, u64_ty, &[a, mask]);
        let a_hi = self.result_op(OP_SHIFT_RIGHT_LOGICAL, u64_ty, &[a, shift]);
        let b_lo = self.result_op(OP_BITWISE_AND, u64_ty, &[b, mask]);
        let b_hi = self.result_op(OP_SHIFT_RIGHT_LOGICAL, u64_ty, &[b, shift]);
        let p0 = self.result_op(OP_I_MUL, u64_ty, &[a_lo, b_lo]);
        let p1 = self.result_op(OP_I_MUL, u64_ty, &[a_lo, b_hi]);
        let p2 = self.result_op(OP_I_MUL, u64_ty, &[a_hi, b_lo]);
        let p3 = self.result_op(OP_I_MUL, u64_ty, &[a_hi, b_hi]);
        let t0 = self.result_op(OP_SHIFT_RIGHT_LOGICAL, u64_ty, &[p0, shift]);
        let t1 = self.result_op(OP_BITWISE_AND, u64_ty, &[p1, mask]);
        let t2 = self.result_op(OP_BITWISE_AND, u64_ty, &[p2, mask]);
        let t01 = self.result_op(OP_I_ADD, u64_ty, &[t0, t1]);
        let total = self.result_op(OP_I_ADD, u64_ty, &[t01, t2]);
        let carry = self.result_op(OP_SHIFT_RIGHT_LOGICAL, u64_ty, &[total, shift]);
        let h1 = self.result_op(OP_SHIFT_RIGHT_LOGICAL, u64_ty, &[p1, shift]);
        let h2 = self.result_op(OP_SHIFT_RIGHT_LOGICAL, u64_ty, &[p2, shift]);
        let h01 = self.result_op(OP_I_ADD, u64_ty, &[p3, h1]);
        let h012 = self.result_op(OP_I_ADD, u64_ty, &[h01, h2]);
        let high = self.result_op(OP_I_ADD, u64_ty, &[h012, carry]);
        let target = spv_ty(self.tt, self.em, &self.vreg_ty(dest)?)?;
        let out = self.bitcast_same(high, u64_ty, target);
        self.store_var(dest, out)
    }

    pub fn emit_unary(&mut self, dest: u32, op: UnaryOp, operand: u32) -> Result<(), BackendError> {
        let src_ty = self.vreg_ty(operand)?;
        let value = self.load_var(operand)?;
        let result_ty = spv_ty(self.tt, self.em, &src_ty)?;
        let id = match op {
            UnaryOp::Negate => {
                let opcode = if is_float_ty(&src_ty) {
                    OP_F_NEGATE
                } else {
                    OP_S_NEGATE
                };
                self.result_op(opcode, result_ty, &[value.id])
            }
            UnaryOp::Not => self.result_op(OP_LOGICAL_NOT, result_ty, &[value.id]),
            UnaryOp::BitNot => self.result_op(OP_NOT, result_ty, &[value.id]),
            UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => value.id,
        };
        self.store_var(dest, id)
    }

    pub fn emit_cast(&mut self, dest: u32, operand: u32, target: &Ty) -> Result<(), BackendError> {
        if !self.has_var(dest) {
            if let Ok(address) = self.addr_of(operand) {
                self.addr.insert(dest, address);
            }
            return Ok(());
        }
        let source = self.vreg_ty(operand)?;
        let value = self.load_var(operand)?;
        let target_ty = spv_ty(self.tt, self.em, target)?;
        let id = self.cast_value(&source, target, value.id, target_ty)?;
        self.store_var(dest, id)
    }

    fn cast_value(
        &mut self,
        source: &Ty,
        target: &Ty,
        value: u32,
        target_ty: u32,
    ) -> Result<u32, BackendError> {
        if source == target {
            return Ok(value);
        }
        let source_ty = spv_ty(self.tt, self.em, source)?;
        match (source, target) {
            (Ty::Int(src), Ty::Int(dst)) => {
                if src.bits() == dst.bits() {
                    return Ok(value);
                }
                let opcode = if src.is_signed() {
                    OP_S_CONVERT
                } else {
                    OP_U_CONVERT
                };
                Ok(self.result_op(opcode, target_ty, &[value]))
            }
            (Ty::F32, Ty::F64) | (Ty::F64, Ty::F32) => {
                Ok(self.result_op(OP_F_CONVERT, target_ty, &[value]))
            }
            (Ty::Int(src), Ty::F32 | Ty::F64) => {
                let opcode = if src.is_signed() {
                    OP_CONVERT_S_TO_F
                } else {
                    OP_CONVERT_U_TO_F
                };
                Ok(self.result_op(opcode, target_ty, &[value]))
            }
            (Ty::F32 | Ty::F64, Ty::Int(dst)) => {
                let opcode = if dst.is_signed() {
                    OP_CONVERT_F_TO_S
                } else {
                    OP_CONVERT_F_TO_U
                };
                Ok(self.result_op(opcode, target_ty, &[value]))
            }
            (Ty::Bool, Ty::Int(dst)) => {
                let one = self.tt.const_int(self.em, target_ty, dst.bits(), 1);
                let zero = self.tt.const_int(self.em, target_ty, dst.bits(), 0);
                Ok(self.result_op(OP_SELECT, target_ty, &[value, one, zero]))
            }
            (Ty::Int(_), Ty::Bool) => {
                let zero = self.tt.const_int(self.em, source_ty, int_width(source)?, 0);
                Ok(self.result_op(OP_I_NOT_EQUAL, target_ty, &[value, zero]))
            }
            _ => Err(BackendError::new(format!(
                "unsupported SPIR-V cast from `{source:?}` to `{target:?}`"
            ))),
        }
    }

    pub fn emit_select(
        &mut self,
        dest: u32,
        condition: u32,
        then_value: u32,
        else_value: u32,
    ) -> Result<(), BackendError> {
        let cond = self.load_var(condition)?;
        let then_val = self.load_var(then_value)?;
        let else_val = self.load_var(else_value)?;
        let ty = self.vreg_ty(then_value)?;
        let ty_id = spv_ty(self.tt, self.em, &ty)?;
        let id = self.result_op(OP_SELECT, ty_id, &[cond.id, then_val.id, else_val.id]);
        self.store_var(dest, id)
    }

    pub fn emit_vector_binary(
        &mut self,
        dest: u32,
        op: BinaryOp,
        left: u32,
        right: u32,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Ty::Vector { element, lanes } = ty else {
            return Err(BackendError::new("VectorBinary requires a vector type"));
        };
        let vec_ty = spv_ty(self.tt, self.em, ty)?;
        let left_vec = self.load_vec_from_addr(left, vec_ty, *element, u32::from(*lanes))?;
        let right_vec = self.load_vec_from_addr(right, vec_ty, *element, u32::from(*lanes))?;
        let opcode = vector_opcode(*element, op)?;
        let result = self.result_op(opcode, vec_ty, &[left_vec, right_vec]);
        self.store_vec_to_addr(dest, result, *element, u32::from(*lanes))
    }

    pub fn emit_vector_unary(
        &mut self,
        dest: u32,
        op: UnaryOp,
        operand: u32,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Ty::Vector { element, lanes } = ty else {
            return Err(BackendError::new("VectorUnary requires a vector type"));
        };
        let vec_ty = spv_ty(self.tt, self.em, ty)?;
        let input = self.load_vec_from_addr(operand, vec_ty, *element, u32::from(*lanes))?;
        let opcode = match op {
            UnaryOp::Negate => {
                if element.is_float() {
                    OP_F_NEGATE
                } else {
                    OP_S_NEGATE
                }
            }
            UnaryOp::BitNot => OP_NOT,
            UnaryOp::Not => OP_LOGICAL_NOT,
            _ => {
                return Err(BackendError::new("unsupported vector unary operator"));
            }
        };
        let result = self.result_op(opcode, vec_ty, &[input]);
        self.store_vec_to_addr(dest, result, *element, u32::from(*lanes))
    }
}
