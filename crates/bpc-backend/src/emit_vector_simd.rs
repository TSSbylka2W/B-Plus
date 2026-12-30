use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{Mem, Reg, VectorOp, Xmm};
use bpc_mir::{MirInstr, MirVReg, VectorSimdKind};
use bpc_typecheck::{IntKind, VectorElement};

fn simd_fast(kind: VectorSimdKind, element: VectorElement, total: u64) -> bool {
    if total != 16 && total != 32 {
        return false;
    }
    match kind {
        VectorSimdKind::Cmpeq => true,
        VectorSimdKind::Max => matches!(element, VectorElement::Int(IntKind::I32)),
        VectorSimdKind::SaturatingAdd | VectorSimdKind::SaturatingSubtract => {
            matches!(element, VectorElement::Int(IntKind::U8))
        }
        VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => {
            matches!(element, VectorElement::Int(kind) if kind.bits() == 32)
        }
        VectorSimdKind::Movemask | VectorSimdKind::ReduceMax => false,
    }
}

impl Emitter<'_> {
    pub(super) fn emit_vector_simd(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        let MirInstr::VectorSimd {
            dest,
            kind,
            left,
            right,
            ty,
        } = instr
        else {
            return Err(BackendError::new("simd instruction expected"));
        };
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(BackendError::new("simd operation on non-vector type"));
        };
        if lanes == 0 {
            return Err(BackendError::new("simd operation on empty vector"));
        }
        let total = u64::from(lanes)
            .checked_mul(element.size())
            .ok_or_else(|| BackendError::new("vector size overflow"))?;
        self.clear_vec_cache();
        if *kind == VectorSimdKind::Movemask {
            if total == 16 {
                return self.emit_simd_movemask(*dest, *left, element, false);
            }
            return self.emit_simd_movemask_scalar(*dest, *left, element, lanes);
        }
        if *kind == VectorSimdKind::ReduceMax {
            if total == 16 && element != VectorElement::F32 {
                return self.emit_simd_reduce_max(*dest, *left, element, false);
            }
            return self.emit_simd_reduce_max_scalar(*dest, *left, element, lanes);
        }
        if !simd_fast(*kind, element, total) {
            return self.emit_simd_scalar(*dest, *kind, *left, *right, element, lanes);
        }
        if total == 32 && self.vec_avx {
            self.emit_simd_avx(*dest, *kind, *left, *right, element)
        } else {
            self.emit_simd_sse(*dest, *kind, *left, *right, element, total == 32)
        }
    }

    fn emit_simd_avx(
        &mut self,
        dest: MirVReg,
        kind: VectorSimdKind,
        left: MirVReg,
        right: MirVReg,
        element: VectorElement,
    ) -> Result<(), BackendError> {
        let left_mem = self.vector_mem(left)?;
        self.asm.avx_movdqu_load(Xmm::X0, left_mem);
        let right_mem = self.vector_mem(right)?;
        self.asm.avx_movdqu_load(Xmm::X1, right_mem);
        self.emit_simd_avx_body(kind, element)?;
        let dest_mem = self.vector_mem(dest)?;
        self.asm.avx_movdqu_store(dest_mem, Xmm::X0);
        Ok(())
    }

    fn emit_simd_avx_body(
        &mut self,
        kind: VectorSimdKind,
        element: VectorElement,
    ) -> Result<(), BackendError> {
        match kind {
            VectorSimdKind::Max => self.asm.avx_vpmaxsd_reg(Xmm::X0, Xmm::X0, Xmm::X1),
            VectorSimdKind::SaturatingAdd => {
                self.emit_avx_saturating(VectorOp::SaturatingAdd, element)?;
            }
            VectorSimdKind::SaturatingSubtract => {
                self.emit_avx_saturating(VectorOp::SaturatingSubtract, element)?;
            }
            VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => {
                self.emit_avx_galois(kind);
            }
            VectorSimdKind::Cmpeq => self.emit_simd_cmpeq_avx(element),
            VectorSimdKind::Movemask | VectorSimdKind::ReduceMax => {
                return Err(BackendError::new("scalar simd result handled separately"));
            }
        }
        Ok(())
    }

    fn emit_avx_saturating(
        &mut self,
        op: VectorOp,
        element: VectorElement,
    ) -> Result<(), BackendError> {
        if element.size() != 1 {
            return Err(BackendError::new("saturating simd requires byte lanes"));
        }
        self.asm.avx_vector_reg(op, 1, Xmm::X0, Xmm::X0, Xmm::X1);
        Ok(())
    }

    fn emit_avx_galois(&mut self, kind: VectorSimdKind) {
        let op = if kind == VectorSimdKind::GaloisAdd {
            VectorOp::Add
        } else {
            VectorOp::Subtract
        };
        self.asm.avx_vector_reg(op, 4, Xmm::X0, Xmm::X0, Xmm::X1);
        self.asm.avx_movdqa_reg(Xmm::X2, Xmm::X0);
        self.asm.avx_psrld_imm(Xmm::X2, 31);
        self.asm.avx_pcmpeqd_reg(Xmm::X3, Xmm::X3, Xmm::X3);
        self.asm.avx_psrld_imm(Xmm::X3, 1);
        self.asm
            .avx_vector_reg(VectorOp::And, 4, Xmm::X0, Xmm::X0, Xmm::X3);
        self.asm
            .avx_vector_reg(VectorOp::Add, 4, Xmm::X0, Xmm::X0, Xmm::X2);
    }

    fn emit_simd_sse(
        &mut self,
        dest: MirVReg,
        kind: VectorSimdKind,
        left: MirVReg,
        right: MirVReg,
        element: VectorElement,
        wide: bool,
    ) -> Result<(), BackendError> {
        self.load_into(dest, Reg::R10)?;
        let offsets: &[i32] = if wide { &[0, 16] } else { &[0] };
        for offset in offsets {
            self.load_into(left, Reg::R11)?;
            self.asm
                .movdqu_xmm_mem(Xmm::X0, Mem::new(Reg::R11, *offset));
            self.load_into(right, Reg::R11)?;
            self.asm
                .movdqu_xmm_mem(Xmm::X1, Mem::new(Reg::R11, *offset));
            self.emit_simd_sse_body(kind, element)?;
            self.asm
                .movdqu_mem_xmm(Mem::new(Reg::R10, *offset), Xmm::X0);
        }
        Ok(())
    }

    fn emit_simd_sse_body(
        &mut self,
        kind: VectorSimdKind,
        element: VectorElement,
    ) -> Result<(), BackendError> {
        match kind {
            VectorSimdKind::Max => self.asm.pmaxsd_xmm(Xmm::X0, Xmm::X1),
            VectorSimdKind::SaturatingAdd | VectorSimdKind::SaturatingSubtract => {
                if element.size() != 1 {
                    return Err(BackendError::new("saturating simd requires byte lanes"));
                }
                let op = if kind == VectorSimdKind::SaturatingAdd {
                    VectorOp::SaturatingAdd
                } else {
                    VectorOp::SaturatingSubtract
                };
                self.asm.vector_sse_reg(op, 1, Xmm::X0, Xmm::X1);
            }
            VectorSimdKind::GaloisAdd | VectorSimdKind::GaloisSubtract => {
                let op = if kind == VectorSimdKind::GaloisAdd {
                    VectorOp::Add
                } else {
                    VectorOp::Subtract
                };
                self.asm.vector_sse_reg(op, 4, Xmm::X0, Xmm::X1);
                self.asm.movdqa_xmm(Xmm::X2, Xmm::X0);
                self.asm.psrld_xmm(Xmm::X2, 31);
                self.asm.pcmpeqd_xmm_reg(Xmm::X3, Xmm::X3);
                self.asm.psrld_xmm(Xmm::X3, 1);
                self.asm.vector_sse_reg(VectorOp::And, 4, Xmm::X0, Xmm::X3);
                self.asm.vector_sse_reg(VectorOp::Add, 4, Xmm::X0, Xmm::X2);
            }
            VectorSimdKind::Cmpeq => self.emit_simd_cmpeq_sse(element),
            VectorSimdKind::Movemask | VectorSimdKind::ReduceMax => {
                return Err(BackendError::new("scalar simd result handled separately"));
            }
        }
        Ok(())
    }
}
