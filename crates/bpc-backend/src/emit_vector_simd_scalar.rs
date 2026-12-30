use crate::emit::Emitter;
use crate::emit_vector_lane::lane_mem;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, FloatOp, Reg, Shift, Xmm};
use bpc_mir::{MirVReg, VectorSimdKind};
use bpc_typecheck::VectorElement;

impl Emitter<'_> {
    pub(super) fn emit_simd_scalar(
        &mut self,
        dest: MirVReg,
        kind: VectorSimdKind,
        left: MirVReg,
        right: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        match kind {
            VectorSimdKind::Max => self.emit_simd_max_scalar(dest, left, right, element, lanes),
            VectorSimdKind::Cmpeq => self.emit_simd_cmpeq_scalar(dest, left, right, element, lanes),
            VectorSimdKind::SaturatingAdd | VectorSimdKind::SaturatingSubtract => {
                self.emit_simd_saturate_scalar(dest, kind, left, right, element, lanes)
            }
            VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => {
                self.emit_simd_galois_scalar(dest, kind, left, right, element, lanes)
            }
            VectorSimdKind::Movemask | VectorSimdKind::ReduceMax => {
                Err(BackendError::new("unexpected scalar simd result kind"))
            }
        }
    }

    pub(super) fn emit_simd_movemask_scalar(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let width = element.size();
        let shift = u8::try_from(width * 8 - 1).map_err(|_| BackendError::new("lane width"))?;
        self.load_into(left, Reg::R11)?;
        self.asm.mov_imm64(Reg::Rax, 0);
        for lane in 0..u64::from(lanes).min(64) {
            let offset = lane * width;
            let input = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rcx, input, width, false);
            self.asm.shift_imm8(Shift::RightLogical, Reg::Rcx, shift);
            if lane > 0 {
                let amount = u8::try_from(lane).map_err(|_| BackendError::new("lane shift"))?;
                self.asm.shift_imm8(Shift::Left, Reg::Rcx, amount);
            }
            self.asm.alu_reg(AluOp::Or, Reg::Rax, Reg::Rcx);
        }
        self.store_from(dest, Reg::Rax)
    }

    pub(super) fn emit_simd_reduce_max_scalar(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let width = element.size();
        let signed = element.int_kind().is_some_and(|kind| kind.is_signed());
        self.load_into(left, Reg::R11)?;
        let first = lane_mem(Reg::R11, 0)?;
        self.load_lane_bits(Reg::Rax, first, width, signed);
        for lane in 1..u64::from(lanes) {
            let input = lane_mem(Reg::R11, lane * width)?;
            self.load_lane_bits(Reg::Rcx, input, width, signed);
            self.emit_lane_max_bits(element, Reg::Rax, Reg::Rcx);
        }
        if element == VectorElement::F32 {
            self.asm.movq_xmm(Xmm::X0, Reg::Rax);
            self.asm.cvtss2sd(Xmm::X0, Xmm::X0);
            self.asm.movq_gp(Reg::Rax, Xmm::X0);
        }
        self.store_from(dest, Reg::Rax)
    }

    fn emit_simd_max_scalar(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        right: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let width = element.size();
        let signed = element.int_kind().is_some_and(|kind| kind.is_signed());
        self.load_into(dest, Reg::R10)?;
        for lane in 0..u64::from(lanes) {
            let offset = lane * width;
            self.load_into(left, Reg::R11)?;
            let left_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rax, left_mem, width, signed);
            self.load_into(right, Reg::R11)?;
            let right_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rcx, right_mem, width, signed);
            self.emit_lane_max_bits(element, Reg::Rax, Reg::Rcx);
            let dest_mem = lane_mem(Reg::R10, offset)?;
            self.store_lane_bits(dest_mem, Reg::Rax, width);
        }
        Ok(())
    }

    fn emit_simd_cmpeq_scalar(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        right: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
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
            self.emit_lane_eq_mask(element, Reg::Rax, Reg::Rcx);
            let dest_mem = lane_mem(Reg::R10, offset)?;
            self.store_lane_bits(dest_mem, Reg::Rax, width);
        }
        Ok(())
    }

    pub(super) fn emit_lane_max_bits(&mut self, element: VectorElement, left: Reg, right: Reg) {
        if let Some(kind) = element.int_kind() {
            self.asm.alu_reg(AluOp::Compare, left, right);
            let cond = if kind.is_signed() {
                Cond::Less
            } else {
                Cond::Below
            };
            self.asm.cmov(cond, left, right);
            return;
        }
        self.asm.movq_xmm(Xmm::X0, left);
        self.asm.movq_xmm(Xmm::X1, right);
        if element == VectorElement::F32 {
            self.asm.ucomiss_xmm(Xmm::X0, Xmm::X1);
        } else {
            self.asm.alu_xmm(FloatOp::Compare, Xmm::X0, Xmm::X1);
        }
        let keep_left = self.asm.label();
        self.asm.jump_if(Cond::Parity, keep_left);
        self.asm.cmov(Cond::Below, left, right);
        self.asm.bind(keep_left);
    }

    fn emit_lane_eq_mask(&mut self, element: VectorElement, left: Reg, right: Reg) {
        if element.is_float() {
            self.asm.movq_xmm(Xmm::X0, left);
            self.asm.movq_xmm(Xmm::X1, right);
            if element == VectorElement::F32 {
                self.asm.ucomiss_xmm(Xmm::X0, Xmm::X1);
            } else {
                self.asm.alu_xmm(FloatOp::Compare, Xmm::X0, Xmm::X1);
            }
            self.asm.setcc(Cond::Equal, left);
            self.asm.movzx8(left, left);
            self.asm.setcc(Cond::NotParity, Reg::Rcx);
            self.asm.movzx8(Reg::Rcx, Reg::Rcx);
            self.asm.alu_reg(AluOp::And, left, Reg::Rcx);
        } else {
            self.asm.alu_reg(AluOp::Compare, left, right);
            self.asm.setcc(Cond::Equal, left);
            self.asm.movzx8(left, left);
        }
        self.asm.neg(left);
    }
}
