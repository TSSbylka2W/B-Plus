use crate::emit::Emitter;
use crate::emit_vector_lane::lane_mem;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, FloatOp, Mem, Reg, VectorOp, Xmm};
use bpc_mir::{MirInstr, MirVReg};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{Ty, VectorElement};

fn vector_bytes(ty: &Ty) -> Result<u64, BackendError> {
    let Some((element, lanes)) = ty.vector_parts() else {
        return Err(BackendError::new("vector operation on non-vector type"));
    };
    u64::from(lanes)
        .checked_mul(element.size())
        .ok_or_else(|| BackendError::new("vector size overflow"))
}

fn compare_cond(op: BinaryOp, signed: bool) -> Result<Cond, BackendError> {
    let cond = match op {
        BinaryOp::Equal => Cond::Equal,
        BinaryOp::NotEqual => Cond::NotEqual,
        BinaryOp::Less => {
            if signed {
                Cond::Less
            } else {
                Cond::Below
            }
        }
        BinaryOp::LessEqual => {
            if signed {
                Cond::LessEqual
            } else {
                Cond::BelowEqual
            }
        }
        BinaryOp::Greater => {
            if signed {
                Cond::Greater
            } else {
                Cond::Above
            }
        }
        BinaryOp::GreaterEqual => {
            if signed {
                Cond::GreaterEqual
            } else {
                Cond::AboveEqual
            }
        }
        _ => return Err(BackendError::new("unsupported vector comparison")),
    };
    Ok(cond)
}

fn float_compare_cond(op: BinaryOp) -> Result<(Cond, Cond, bool), BackendError> {
    let result = match op {
        BinaryOp::Equal => (Cond::Equal, Cond::NotParity, false),
        BinaryOp::NotEqual => (Cond::NotEqual, Cond::Parity, true),
        BinaryOp::Less => (Cond::Below, Cond::NotParity, false),
        BinaryOp::LessEqual => (Cond::BelowEqual, Cond::NotParity, false),
        BinaryOp::Greater => (Cond::Above, Cond::NotParity, false),
        BinaryOp::GreaterEqual => (Cond::AboveEqual, Cond::NotParity, false),
        _ => return Err(BackendError::new("unsupported vector comparison")),
    };
    Ok(result)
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
        let Some((element, _)) = ty.vector_parts() else {
            return Err(BackendError::new("vector operation on non-vector type"));
        };
        let float_negate = element.is_float() && *op == UnaryOp::Negate;
        let integer_not = !element.is_float() && *op == UnaryOp::BitNot;
        if !float_negate && !integer_not {
            return Err(BackendError::new("unsupported vector unary operator"));
        }
        let total = vector_bytes(ty)?;
        self.clear_vec_cache();
        self.load_into(*dest, Reg::R10)?;
        self.load_into(*operand, Reg::R11)?;
        if float_negate {
            let shift = match element {
                VectorElement::F32 => 31,
                VectorElement::F64 => 63,
                VectorElement::Int(_) => return Err(BackendError::new("float vector expected")),
            };
            match total {
                16 => self.negate_float_sse(0, shift, element),
                32 if self.vec_avx => {
                    self.asm.avx_movdqu_load(Xmm::X0, Mem::new(Reg::R11, 0));
                    self.asm.avx_pcmpeqd_reg(Xmm::X1, Xmm::X1, Xmm::X1);
                    if shift == 31 {
                        self.asm.avx_pslld_imm(Xmm::X1, 31);
                    } else {
                        self.asm.avx_psllq_imm(Xmm::X1, 63);
                    }
                    self.asm
                        .avx_vector_reg(VectorOp::Xor, 1, Xmm::X0, Xmm::X0, Xmm::X1);
                    self.asm.avx_movdqu_store(Mem::new(Reg::R10, 0), Xmm::X0);
                }
                32 => {
                    self.negate_float_sse(0, shift, element);
                    self.negate_float_sse(16, shift, element);
                }
                _ => self.emit_vector_unary_scalar(*dest, *op, *operand, ty)?,
            }
            return Ok(());
        }
        match total {
            16 => self.not_sse(*dest, Xmm::X0, 0),
            32 if self.vec_avx => self.not_avx(*dest),
            32 => {
                self.not_sse(*dest, Xmm::X0, 0);
                self.not_sse(*dest, Xmm::X0, 16);
            }
            _ => self.emit_vector_unary_scalar(*dest, *op, *operand, ty)?,
        }
        let _ = dest;
        Ok(())
    }

    fn negate_float_sse(&mut self, offset: i32, shift: u8, element: VectorElement) {
        self.asm.movdqu_xmm_mem(Xmm::X0, Mem::new(Reg::R11, offset));
        self.asm.pcmpeqd_xmm_reg(Xmm::X1, Xmm::X1);
        if element == VectorElement::F32 {
            self.asm.pslld_xmm(Xmm::X1, shift);
        } else {
            self.asm.psllq_xmm(Xmm::X1, shift);
        }
        self.asm.pxor_xmm(Xmm::X0, Xmm::X1);
        self.asm.movdqu_mem_xmm(Mem::new(Reg::R10, offset), Xmm::X0);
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
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(BackendError::new("vector operation on non-vector type"));
        };
        let false_label = self.asm.label();
        let join = self.asm.label();
        let width = element.size();
        let lane_op = if *op == BinaryOp::NotEqual {
            BinaryOp::Equal
        } else {
            *op
        };
        self.clear_vec_cache();
        for lane in 0..u64::from(lanes) {
            let offset = lane * width;
            self.emit_compare_lane(lane_op, element, *left, *right, offset)?;
            self.asm.test(Reg::Rax, Reg::Rax);
            self.asm.jump_if(Cond::Equal, false_label);
        }
        self.asm.mov_imm64(Reg::Rax, 1);
        self.asm.jump(join);
        self.asm.bind(false_label);
        self.asm.mov_imm64(Reg::Rax, 0);
        self.asm.bind(join);
        if *op == BinaryOp::NotEqual {
            self.asm.alu_imm32(AluOp::Xor, Reg::Rax, 1);
        }
        self.store(*dest)
    }

    fn emit_compare_lane(
        &mut self,
        op: BinaryOp,
        element: VectorElement,
        left: MirVReg,
        right: MirVReg,
        offset: u64,
    ) -> Result<(), BackendError> {
        let width = element.size();
        self.load_into(left, Reg::R11)?;
        let left_mem = lane_mem(Reg::R11, offset)?;
        let signed = element.int_kind().is_some_and(|kind| kind.is_signed());
        self.load_lane_bits(Reg::Rax, left_mem, width, signed);
        self.load_into(right, Reg::R11)?;
        let right_mem = lane_mem(Reg::R11, offset)?;
        self.load_lane_bits(Reg::Rcx, right_mem, width, signed);
        if element.is_float() {
            self.emit_float_compare_lane(op, element, width)?;
        } else {
            let cond = compare_cond(op, signed)?;
            self.asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rcx);
            self.asm.setcc(cond, Reg::Rax);
            self.asm.movzx8(Reg::Rax, Reg::Rax);
        }
        Ok(())
    }

    fn emit_float_compare_lane(
        &mut self,
        op: BinaryOp,
        element: VectorElement,
        width: u64,
    ) -> Result<(), BackendError> {
        self.asm.movq_xmm(Xmm::X0, Reg::Rax);
        self.asm.movq_xmm(Xmm::X1, Reg::Rcx);
        if element == VectorElement::F32 {
            self.asm.ucomiss_xmm(Xmm::X0, Xmm::X1);
        } else {
            self.asm.alu_xmm(FloatOp::Compare, Xmm::X0, Xmm::X1);
        }
        let (primary, auxiliary, is_not_equal) = float_compare_cond(op)?;
        let _ = width;
        self.asm.setcc(primary, Reg::Rax);
        self.asm.movzx8(Reg::Rax, Reg::Rax);
        self.asm.setcc(auxiliary, Reg::Rcx);
        self.asm.movzx8(Reg::Rcx, Reg::Rcx);
        let combine = if is_not_equal { AluOp::Or } else { AluOp::And };
        self.asm.alu_reg(combine, Reg::Rax, Reg::Rcx);
        Ok(())
    }
}
