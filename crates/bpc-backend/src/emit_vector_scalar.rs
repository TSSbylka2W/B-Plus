use crate::emit::Emitter;
use crate::emit_vector_lane::lane_mem;
use crate::error::BackendError;
use crate::x64::{AluOp, FloatOp, Reg, Xmm};
use bpc_mir::MirVReg;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{Ty, VectorElement};

impl Emitter<'_> {
    pub(super) fn emit_vector_binary_scalar(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(BackendError::new("vector operation on non-vector type"));
        };
        if element.is_float() {
            self.emit_vector_float_binary(dest, op, left, right, element, lanes)
        } else {
            self.emit_vector_int_binary(dest, op, left, right, element, lanes)
        }
    }

    fn emit_vector_int_binary(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let alu = match op {
            BinaryOp::Add => AluOp::Add,
            BinaryOp::Subtract => AluOp::Subtract,
            BinaryOp::BitAnd => AluOp::And,
            BinaryOp::BitOr => AluOp::Or,
            BinaryOp::BitXor => AluOp::Xor,
            _ => return Err(BackendError::new("unsupported vector operator")),
        };
        let width = element.size();
        self.load_into(dest, Reg::R10)?;
        for lane in 0..u64::from(lanes) {
            let offset = lane * width;
            self.load_into(left, Reg::R11)?;
            let left_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rax, left_mem, width, false);
            self.load_into(right, Reg::R11)?;
            let right_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rcx, right_mem, width, false);
            self.asm.alu_reg(alu, Reg::Rax, Reg::Rcx);
            let dest_mem = lane_mem(Reg::R10, offset)?;
            self.store_lane_bits(dest_mem, Reg::Rax, width);
        }
        Ok(())
    }

    fn emit_vector_float_binary(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let float_op = match op {
            BinaryOp::Add => FloatOp::Add,
            BinaryOp::Subtract => FloatOp::Subtract,
            BinaryOp::Multiply => FloatOp::Multiply,
            BinaryOp::Divide => FloatOp::Divide,
            _ => return Err(BackendError::new("unsupported vector operator")),
        };
        let width = element.size();
        let is_f32 = element == VectorElement::F32;
        self.load_into(dest, Reg::R10)?;
        for lane in 0..u64::from(lanes) {
            let offset = lane * width;
            self.load_into(left, Reg::R11)?;
            let left_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rax, left_mem, width, false);
            self.asm.movq_xmm(Xmm::X0, Reg::Rax);
            self.load_into(right, Reg::R11)?;
            let right_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rax, right_mem, width, false);
            self.asm.movq_xmm(Xmm::X1, Reg::Rax);
            if is_f32 {
                self.asm.alu_xmm32(float_op, Xmm::X0, Xmm::X1);
            } else {
                self.asm.alu_xmm(float_op, Xmm::X0, Xmm::X1);
            }
            self.asm.movq_gp(Reg::Rax, Xmm::X0);
            let dest_mem = lane_mem(Reg::R10, offset)?;
            self.store_lane_bits(dest_mem, Reg::Rax, width);
        }
        Ok(())
    }

    pub(super) fn emit_vector_unary_scalar(
        &mut self,
        dest: MirVReg,
        op: UnaryOp,
        operand: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(BackendError::new("vector operation on non-vector type"));
        };
        let float_negate = element.is_float() && op == UnaryOp::Negate;
        let integer_not = !element.is_float() && op == UnaryOp::BitNot;
        if !float_negate && !integer_not {
            return Err(BackendError::new("unsupported vector unary operator"));
        }
        let width = element.size();
        let mask = match element {
            VectorElement::F32 => 0x8000_0000_u64,
            VectorElement::F64 => 0x8000_0000_0000_0000_u64,
            VectorElement::Int(_) => 0,
        };
        self.load_into(dest, Reg::R10)?;
        for lane in 0..u64::from(lanes) {
            let offset = lane * width;
            self.load_into(operand, Reg::R11)?;
            let input_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rax, input_mem, width, false);
            if float_negate {
                self.asm.mov_imm64(Reg::Rcx, mask);
                self.asm.alu_reg(AluOp::Xor, Reg::Rax, Reg::Rcx);
            } else {
                self.asm.not(Reg::Rax);
            }
            let dest_mem = lane_mem(Reg::R10, offset)?;
            self.store_lane_bits(dest_mem, Reg::Rax, width);
        }
        Ok(())
    }
}
