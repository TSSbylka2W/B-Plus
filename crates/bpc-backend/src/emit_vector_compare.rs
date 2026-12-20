use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, Mem, Reg, VectorOp, Xmm};
use bpc_mir::{MirInstr, MirVReg};
use bpc_parser::ast::{BinaryOp, UnaryOp};

fn vector_bytes(ty: &bpc_typecheck::Ty) -> Result<u64, BackendError> {
    let Some((element, lanes)) = ty.vector_parts() else {
        return Err(BackendError::new("vector operation on non-vector type"));
    };
    u64::from(lanes)
        .checked_mul(element.size())
        .ok_or_else(|| BackendError::new("vector size overflow"))
}

impl Emitter<'_> {
    pub(super) fn emit_vector_unary(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        let MirInstr::VectorUnary {
            dest,
            op,
            operand,
            ty,
        } = instr
        else {
            return Err(BackendError::new("vector unary instruction expected"));
        };
        if *op != UnaryOp::BitNot {
            return Err(BackendError::new("unsupported vector unary operator"));
        }
        let total = vector_bytes(ty)?;
        self.clear_vec_cache();
        self.load_into(*dest, Reg::R10)?;
        self.load_into(*operand, Reg::R11)?;
        match total {
            16 => self.not_sse(*dest, Xmm::X0, 0),
            32 if self.vec_avx => self.not_avx(*dest),
            32 => {
                self.not_sse(*dest, Xmm::X0, 0);
                self.not_sse(*dest, Xmm::X0, 16);
            }
            _ => return Err(BackendError::new("unsupported vector byte size")),
        }
        let _ = dest;
        Ok(())
    }

    fn not_sse(&mut self, _dest: MirVReg, xmm: Xmm, offset: i32) {
        self.asm.movdqu_xmm_mem(xmm, Mem::new(Reg::R11, offset));
        self.asm.pcmpeqd_xmm_reg(Xmm::X1, Xmm::X1);
        self.asm.pxor_xmm(xmm, Xmm::X1);
        self.asm.movdqu_mem_xmm(Mem::new(Reg::R10, offset), xmm);
    }

    fn not_avx(&mut self, _dest: MirVReg) {
        self.asm.avx_movdqu_load(Xmm::X0, Mem::new(Reg::R11, 0));
        self.asm.avx_pcmpeqd_reg(Xmm::X1, Xmm::X1, Xmm::X1);
        self.asm
            .avx_vector_reg(VectorOp::Xor, 1, Xmm::X0, Xmm::X0, Xmm::X1);
        self.asm.avx_movdqu_store(Mem::new(Reg::R10, 0), Xmm::X0);
    }

    pub(super) fn emit_vector_compare(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        let MirInstr::VectorCompare {
            dest,
            op,
            left,
            right,
            ty,
        } = instr
        else {
            return Err(BackendError::new("vector compare instruction expected"));
        };
        let cond = match op {
            BinaryOp::Equal => Cond::Equal,
            BinaryOp::NotEqual => Cond::NotEqual,
            _ => return Err(BackendError::new("unsupported vector comparison")),
        };
        let total = vector_bytes(ty)?;
        self.clear_vec_cache();
        self.load_into(*left, Reg::R10)?;
        self.load_into(*right, Reg::R11)?;
        match total {
            16 => self.compare_sse(cond),
            32 if self.vec_avx => {
                self.asm.avx_movdqu_load(Xmm::X0, Mem::new(Reg::R10, 0));
                self.asm
                    .avx_pcmpeqb_mem(Xmm::X0, Xmm::X0, Mem::new(Reg::R11, 0));
                self.asm.avx_vpmovmskb_gp(Reg::Rax, Xmm::X0);
                self.asm.movsxd_reg(Reg::Rax, Reg::Rax);
                self.asm.alu_imm32(AluOp::Compare, Reg::Rax, -1);
            }
            32 => {
                self.asm.movdqu_xmm_mem(Xmm::X0, Mem::new(Reg::R10, 0));
                self.asm.movdqu_xmm_mem(Xmm::X1, Mem::new(Reg::R11, 0));
                self.asm.pcmpeqb_xmm_reg(Xmm::X0, Xmm::X1);
                self.asm.pmovmskb_gp(Reg::Rax, Xmm::X0);
                self.asm.movdqu_xmm_mem(Xmm::X0, Mem::new(Reg::R10, 16));
                self.asm.movdqu_xmm_mem(Xmm::X1, Mem::new(Reg::R11, 16));
                self.asm.pcmpeqb_xmm_reg(Xmm::X0, Xmm::X1);
                self.asm.pmovmskb_gp(Reg::Rcx, Xmm::X0);
                self.asm.alu_reg(AluOp::And, Reg::Rax, Reg::Rcx);
                self.asm.alu_imm32(AluOp::Compare, Reg::Rax, 0xFFFF);
            }
            _ => return Err(BackendError::new("unsupported vector byte size")),
        }
        self.asm.setcc(cond, Reg::Rax);
        self.asm.movzx8(Reg::Rax, Reg::Rax);
        self.store(*dest)
    }

    fn compare_sse(&mut self, cond: Cond) {
        self.asm.movdqu_xmm_mem(Xmm::X0, Mem::new(Reg::R10, 0));
        self.asm.movdqu_xmm_mem(Xmm::X1, Mem::new(Reg::R11, 0));
        self.asm.pcmpeqb_xmm_reg(Xmm::X0, Xmm::X1);
        self.asm.pmovmskb_gp(Reg::Rax, Xmm::X0);
        self.asm.alu_imm32(AluOp::Compare, Reg::Rax, 0xFFFF);
        self.asm.setcc(cond, Reg::Rax);
        self.asm.movzx8(Reg::Rax, Reg::Rax);
    }
}
