use crate::emit::Emitter;
use crate::emit_vector_lane::lane_mem;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, Reg, Shift};
use bpc_mir::{MirVReg, VectorSimdKind};
use bpc_typecheck::VectorElement;

impl Emitter<'_> {
    pub(super) fn emit_simd_saturate_scalar(
        &mut self,
        dest: MirVReg,
        kind: VectorSimdKind,
        left: MirVReg,
        right: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let Some(int_kind) = element.int_kind() else {
            return Err(BackendError::new("saturating simd requires integer lanes"));
        };
        let width = element.size();
        let bits = int_kind.bits();
        let signed = int_kind.is_signed();
        let add = kind == VectorSimdKind::SaturatingAdd;
        self.load_into(dest, Reg::R10)?;
        for lane in 0..u64::from(lanes) {
            let offset = lane * width;
            self.load_into(left, Reg::R11)?;
            let left_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rax, left_mem, width, signed);
            self.load_into(right, Reg::R11)?;
            let right_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rcx, right_mem, width, signed);
            if signed {
                self.emit_signed_saturating_lane(add, bits, Reg::Rax, Reg::Rcx);
            } else {
                self.emit_unsigned_saturating_lane(add, bits, Reg::Rax, Reg::Rcx);
            }
            let dest_mem = lane_mem(Reg::R10, offset)?;
            self.store_lane_bits(dest_mem, Reg::Rax, width);
        }
        Ok(())
    }

    fn emit_signed_saturating_lane(&mut self, add: bool, bits: u32, left: Reg, right: Reg) {
        let alu = if add { AluOp::Add } else { AluOp::Subtract };
        self.asm.alu_reg(alu, left, right);
        if bits < 64 {
            let max = (1_i64 << (bits - 1)) - 1;
            let min = -(1_i64 << (bits - 1));
            self.asm.mov_imm64(right, max.cast_unsigned());
            self.asm.alu_reg(AluOp::Compare, left, right);
            self.asm.cmov(Cond::Greater, left, right);
            self.asm.mov_imm64(right, min.cast_unsigned());
            self.asm.alu_reg(AluOp::Compare, left, right);
            self.asm.cmov(Cond::Less, left, right);
            return;
        }
        let done = self.asm.label();
        let positive = self.asm.label();
        self.asm.jump_if(Cond::NoOverflow, done);
        self.asm.test(left, left);
        self.asm.jump_if(Cond::NotSign, positive);
        self.asm.mov_imm64(left, i64::MAX.cast_unsigned());
        self.asm.jump(done);
        self.asm.bind(positive);
        self.asm.mov_imm64(left, i64::MIN.cast_unsigned());
        self.asm.bind(done);
    }

    fn emit_unsigned_saturating_lane(&mut self, add: bool, bits: u32, left: Reg, right: Reg) {
        let alu = if add { AluOp::Add } else { AluOp::Subtract };
        self.asm.alu_reg(alu, left, right);
        if !add {
            self.asm.mov_imm64(right, 0);
            self.asm.cmov(Cond::Below, left, right);
            return;
        }
        let max = if bits >= 64 {
            u64::MAX
        } else {
            (1_u64 << bits) - 1
        };
        if bits < 64 {
            self.asm.mov_imm64(right, max);
            self.asm.alu_reg(AluOp::Compare, left, right);
            self.asm.cmov(Cond::Above, left, right);
            return;
        }
        self.asm.mov_imm64(right, max);
        self.asm.cmov(Cond::Below, left, right);
    }

    pub(super) fn emit_simd_galois_scalar(
        &mut self,
        dest: MirVReg,
        kind: VectorSimdKind,
        left: MirVReg,
        right: MirVReg,
        element: VectorElement,
        lanes: u8,
    ) -> Result<(), BackendError> {
        let Some(int_kind) = element.int_kind() else {
            return Err(BackendError::new(
                "Galois vector add requires 32-bit integer lanes",
            ));
        };
        if int_kind.bits() != 32 {
            return Err(BackendError::new(
                "Galois vector add requires 32-bit integer lanes",
            ));
        }
        let add = kind == VectorSimdKind::GaloisAdd;
        self.load_into(dest, Reg::R10)?;
        for lane in 0..u64::from(lanes) {
            let offset = lane * 4;
            self.load_into(left, Reg::R11)?;
            let left_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rax, left_mem, 4, false);
            self.load_into(right, Reg::R11)?;
            let right_mem = lane_mem(Reg::R11, offset)?;
            self.load_lane_bits(Reg::Rcx, right_mem, 4, false);
            if add {
                self.asm.alu_reg32(AluOp::Add, Reg::Rax, Reg::Rcx);
            } else {
                self.asm.alu_reg32(AluOp::Subtract, Reg::Rax, Reg::Rcx);
            }
            self.asm.mov_reg(Reg::Rcx, Reg::Rax);
            self.asm.alu_imm32(AluOp::And, Reg::Rax, 0x7FFF_FFFF);
            self.asm.shift_imm8(Shift::RightLogical, Reg::Rcx, 31);
            self.asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx);
            let dest_mem = lane_mem(Reg::R10, offset)?;
            self.store_lane_bits(dest_mem, Reg::Rax, 4);
        }
        Ok(())
    }
}
