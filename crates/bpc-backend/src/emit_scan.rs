use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{AluOp, Mem, Reg, Shift, Xmm};
use bpc_mir::MirInstr;
use bpc_typecheck::Ty;

fn scanner_bytes(ty: &Ty) -> Result<usize, BackendError> {
    match ty.fixed_bytes() {
        Some(16) => Ok(16),
        Some(32) => Ok(32),
        _ => Err(BackendError::new(
            "scanner operation requires 16 or 32 bytes",
        )),
    }
}

impl Emitter<'_> {
    pub(super) fn emit_scan_eq(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        let MirInstr::ScanEq {
            dest,
            source,
            byte,
            ty,
        } = instr
        else {
            return Err(BackendError::new("scan_eq instruction expected"));
        };
        let width = scanner_bytes(ty)?;
        self.clear_vec_cache();
        self.load_into(*source, Reg::R10)?;
        self.load_into(*byte, Reg::R11)?;
        if width == 32 && self.vec_avx {
            self.asm.movq_xmm(Xmm::X1, Reg::R11);
            self.asm.avx_vpbroadcastb_reg(Xmm::X1, Xmm::X1);
            self.asm.avx_movdqu_load(Xmm::X0, Mem::new(Reg::R10, 0));
            self.asm.avx_pcmpeqb_reg(Xmm::X1, Xmm::X0, Xmm::X1);
            self.asm.avx_vpmovmskb_gp(Reg::Rax, Xmm::X1);
            return self.store(*dest);
        }
        self.broadcast_byte_sse(Reg::R11);
        self.asm.movdqu_xmm_mem(Xmm::X0, Mem::new(Reg::R10, 0));
        self.asm.pcmpeqb_xmm_reg(Xmm::X0, Xmm::X1);
        self.asm.pmovmskb_gp(Reg::Rax, Xmm::X0);
        if width == 32 {
            self.asm.movdqu_xmm_mem(Xmm::X2, Mem::new(Reg::R10, 16));
            self.asm.pcmpeqb_xmm_reg(Xmm::X2, Xmm::X1);
            self.asm.pmovmskb_gp(Reg::Rcx, Xmm::X2);
            self.asm.shift_imm8(Shift::Left, Reg::Rcx, 16);
            self.asm.alu_reg(AluOp::Or, Reg::Rax, Reg::Rcx);
        }
        self.store(*dest)
    }

    pub(super) fn emit_shuffle_lut(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        let MirInstr::ShuffleLut {
            dest,
            data,
            table,
            ty,
        } = instr
        else {
            return Err(BackendError::new("shuffle_lut instruction expected"));
        };
        let width = scanner_bytes(ty)?;
        self.clear_vec_cache();
        self.load_into(*data, Reg::R10)?;
        self.load_into(*table, Reg::R11)?;
        if width == 32 && self.vec_avx {
            self.asm.avx_movdqu_load(Xmm::X0, Mem::new(Reg::R10, 0));
            self.asm.avx_movdqu_load(Xmm::X1, Mem::new(Reg::R11, 0));
            self.asm.avx_vpshufb_reg(Xmm::X0, Xmm::X1, Xmm::X0);
            self.load_into(*dest, Reg::Rax)?;
            self.asm.avx_movdqu_store(Mem::new(Reg::Rax, 0), Xmm::X0);
            return Ok(());
        }
        self.load_into(*dest, Reg::Rax)?;
        let halves = width / 16;
        for half in 0..halves {
            let offset = i32::try_from(half * 16)
                .map_err(|_| BackendError::new("scanner offset overflow"))?;
            self.asm.movdqu_xmm_mem(Xmm::X0, Mem::new(Reg::R10, offset));
            self.asm.movdqu_xmm_mem(Xmm::X1, Mem::new(Reg::R11, offset));
            self.asm.pshufb_xmm(Xmm::X1, Xmm::X0);
            self.asm.movdqu_mem_xmm(Mem::new(Reg::Rax, offset), Xmm::X1);
        }
        Ok(())
    }

    fn broadcast_byte_sse(&mut self, source: Reg) {
        self.asm.movq_xmm(Xmm::X1, source);
        self.asm.punpcklbw_xmm(Xmm::X1, Xmm::X1);
        self.asm.punpcklwd_xmm(Xmm::X1, Xmm::X1);
        self.asm.pshufd_xmm(Xmm::X1, Xmm::X1, 0);
    }
}
