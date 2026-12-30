use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, Mem, Reg, Shift, Xmm};
use bpc_mir::MirVReg;
use bpc_typecheck::VectorElement;

const VEC_BYTES_WIDE: usize = 32;
const HALF_BYTES: i32 = 16;

impl Emitter<'_> {
    pub(super) fn emit_simd_cmpeq_sse(&mut self, element: VectorElement) {
        match element {
            VectorElement::F32 => self.asm.cmpps_xmm(Xmm::X0, Xmm::X1),
            VectorElement::F64 => self.asm.cmppd_xmm(Xmm::X0, Xmm::X1),
            VectorElement::Int(kind) => match kind.size() {
                1 => self.asm.pcmpeqb_xmm_reg(Xmm::X0, Xmm::X1),
                2 => self.asm.pcmpeqw_xmm_reg(Xmm::X0, Xmm::X1),
                4 => self.asm.pcmpeqd_xmm_reg(Xmm::X0, Xmm::X1),
                _ => self.asm.pcmpeqq_xmm_reg(Xmm::X0, Xmm::X1),
            },
        }
    }

    pub(super) fn emit_simd_cmpeq_avx(&mut self, element: VectorElement) {
        match element {
            VectorElement::F32 => self.asm.avx_cmpps_reg(Xmm::X0, Xmm::X0, Xmm::X1),
            VectorElement::F64 => self.asm.avx_cmppd_reg(Xmm::X0, Xmm::X0, Xmm::X1),
            VectorElement::Int(kind) => match kind.size() {
                1 => self.asm.avx_pcmpeqb_reg(Xmm::X0, Xmm::X0, Xmm::X1),
                2 => self.asm.avx_pcmpeqw_reg(Xmm::X0, Xmm::X0, Xmm::X1),
                4 => self.asm.avx_pcmpeqd_reg(Xmm::X0, Xmm::X0, Xmm::X1),
                _ => self.asm.avx_pcmpeqq_reg(Xmm::X0, Xmm::X0, Xmm::X1),
            },
        }
    }

    fn emit_half_mask(&mut self, target: Reg, source: Xmm, element: VectorElement) {
        match element.size() {
            1 => self.asm.pmovmskb_gp(target, source),
            2 => {
                self.asm.pmovmskb_gp(target, source);
                self.asm.shift_imm8(Shift::RightLogical, target, 1);
                self.asm.alu_imm32(AluOp::And, target, 0x5555);
                for (shift, mask) in [(1_u8, 0x3333), (2, 0x0F0F), (4, 0x00FF)] {
                    self.asm.mov_reg(Reg::Rcx, target);
                    self.asm.shift_imm8(Shift::RightLogical, Reg::Rcx, shift);
                    self.asm.alu_reg(AluOp::Or, target, Reg::Rcx);
                    self.asm.alu_imm32(AluOp::And, target, mask);
                }
            }
            4 => self.asm.movmskps_gp(target, source),
            _ => self.asm.movmskpd_gp(target, source),
        }
    }

    pub(super) fn emit_simd_movemask(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        element: VectorElement,
        wide: bool,
    ) -> Result<(), BackendError> {
        self.load_into(left, Reg::R11)?;
        self.asm.movdqu_xmm_mem(Xmm::X0, Mem::new(Reg::R11, 0));
        self.emit_half_mask(Reg::Rax, Xmm::X0, element);
        if wide {
            self.asm
                .movdqu_xmm_mem(Xmm::X1, Mem::new(Reg::R11, HALF_BYTES));
            self.asm.mov_reg(Reg::R10, Reg::Rax);
            self.emit_half_mask(Reg::Rax, Xmm::X1, element);
            let lane_bytes = element.size().max(1);
            let half_lanes = u8::try_from(16 / lane_bytes).unwrap_or(1);
            self.asm.shift_imm8(Shift::Left, Reg::Rax, half_lanes);
            self.asm.alu_reg(AluOp::Or, Reg::Rax, Reg::R10);
        }
        self.store_from(dest, Reg::Rax)
    }

    fn load_int_lane(&mut self, dest: Reg, mem: Mem, width: u64, signed: bool) {
        match (width, signed) {
            (1, true) => self.asm.movsx8_mem(dest, mem),
            (1, false) => self.asm.movzx8_mem(dest, mem),
            (2, true) => self.asm.movsx16_mem(dest, mem),
            (2, false) => self.asm.movzx16_mem(dest, mem),
            (4, true) => self.asm.movsxd_mem(dest, mem),
            (4, false) => self.asm.mov32_mem(dest, mem),
            _ => self.asm.mov_reg_mem(dest, mem),
        }
    }

    fn load_float_lane(&mut self, dest: Reg, mem: Mem, is_f32: bool) {
        if is_f32 {
            self.asm.mov32_mem(dest, mem);
        } else {
            self.asm.mov_reg_mem(dest, mem);
        }
    }

    pub(super) fn emit_simd_reduce_max(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        element: VectorElement,
        wide: bool,
    ) -> Result<(), BackendError> {
        self.load_into(left, Reg::R11)?;
        let total = if wide { VEC_BYTES_WIDE } else { 16 };
        let width = usize::try_from(element.size()).unwrap_or(1).max(1);
        let count = total / width;
        match element {
            VectorElement::F32 | VectorElement::F64 => {
                self.emit_reduce_max_float(count, width, matches!(element, VectorElement::F32));
            }
            VectorElement::Int(kind) => self.emit_reduce_max_int(count, width, kind.is_signed()),
        }
        self.store_from(dest, Reg::Rax)
    }

    fn emit_reduce_max_float(&mut self, count: usize, width: usize, is_f32: bool) {
        let first = Mem::new(Reg::R11, 0);
        self.load_float_lane(Reg::Rax, first, is_f32);
        self.asm.movq_xmm(Xmm::X0, Reg::Rax);
        for lane in 1..count {
            let offset = i32::try_from(lane * width).unwrap_or(0);
            let mem = Mem::new(Reg::R11, offset);
            self.load_float_lane(Reg::Rax, mem, is_f32);
            self.asm.movq_xmm(Xmm::X1, Reg::Rax);
            if is_f32 {
                self.asm.maxss_xmm(Xmm::X0, Xmm::X1);
            } else {
                self.asm.maxsd_xmm(Xmm::X0, Xmm::X1);
            }
        }
        self.asm.movq_gp(Reg::Rax, Xmm::X0);
    }

    fn emit_reduce_max_int(&mut self, count: usize, width: usize, signed: bool) {
        self.load_int_lane(Reg::Rax, Mem::new(Reg::R11, 0), width as u64, signed);
        for lane in 1..count {
            let offset = i32::try_from(lane * width).unwrap_or(0);
            let mem = Mem::new(Reg::R11, offset);
            self.load_int_lane(Reg::Rcx, mem, width as u64, signed);
            self.asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rcx);
            let cond = if signed { Cond::Less } else { Cond::Below };
            self.asm.cmov(cond, Reg::Rax, Reg::Rcx);
        }
    }
}
