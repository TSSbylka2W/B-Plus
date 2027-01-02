use crate::emit::Emitter;
use crate::error::BackendError;
use crate::text;
use crate::x64::{AluOp, Cond, FloatOp, Reg, Shift, Xmm};
use bpc_mir::{MirConst, MirVReg};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;

impl Emitter<'_> {
    pub(super) fn emit_const(
        &mut self,
        dest: MirVReg,
        value: &MirConst,
    ) -> Result<(), BackendError> {
        let target = self
            .alloc_regs
            .get(dest.index())
            .copied()
            .flatten()
            .unwrap_or(Reg::Rax);
        match value {
            MirConst::Int(value) => self.asm.mov_imm64(target, *value),
            MirConst::Null => self.asm.mov_imm64(target, 0),
            MirConst::Float(text) => {
                let bits = text
                    .parse::<f64>()
                    .map_err(|_| BackendError::new(format!("invalid float literal `{text}`")))?
                    .to_bits();
                self.asm.mov_imm64(target, bits);
            }
            MirConst::String(text)
            | MirConst::Char(text)
            | MirConst::Byte(text)
            | MirConst::ByteString(text) => {
                let decoded = text::decode(text);
                let label = self.layout.string_label(self.asm, decoded.as_bytes());
                self.asm.lea_rip(target, label);
            }
        }
        self.store_from(dest, target)
    }

    pub(super) fn emit_binary(
        &mut self,
        op: BinaryOp,
        ty: &Ty,
        bare_division: bool,
    ) -> Result<(), BackendError> {
        if is_float(ty) {
            return self.emit_float_binary(op);
        }
        let unsigned = crate::emit_util::is_unsigned(ty);
        match op {
            BinaryOp::Add => self.asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx),
            BinaryOp::Subtract => self.asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::Rcx),
            BinaryOp::Multiply => self.asm.imul(Reg::Rax, Reg::Rcx),
            BinaryOp::Divide if bare_division => self.emit_bare_division(false, unsigned),
            BinaryOp::Remainder if bare_division => self.emit_bare_division(true, unsigned),
            BinaryOp::Divide => self.emit_runtime_division(false, unsigned),
            BinaryOp::Remainder => self.emit_runtime_division(true, unsigned),
            BinaryOp::BitAnd => self.asm.alu_reg(AluOp::And, Reg::Rax, Reg::Rcx),
            BinaryOp::BitOr => self.asm.alu_reg(AluOp::Or, Reg::Rax, Reg::Rcx),
            BinaryOp::BitXor => self.asm.alu_reg(AluOp::Xor, Reg::Rax, Reg::Rcx),
            BinaryOp::ShiftLeft => self.asm.shift_cl(Shift::Left, Reg::Rax),
            BinaryOp::ShiftRight => {
                let shift = if unsigned {
                    Shift::RightLogical
                } else {
                    Shift::RightArithmetic
                };
                self.asm.shift_cl(shift, Reg::Rax);
            }
            BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual => {
                if let Some(cond) = crate::emit_opt::compare_cond_for(op, unsigned) {
                    self.emit_compare(cond);
                }
            }
            BinaryOp::LogicalAnd => self.emit_logical(AluOp::And),
            BinaryOp::LogicalOr => self.emit_logical(AluOp::Or),
        }
        Ok(())
    }

    pub(super) fn emit_binary_imm(&mut self, op: BinaryOp, value: i32, ty: &Ty) -> bool {
        if is_float(ty) {
            return false;
        }
        if let Some(cond) = crate::emit_opt::compare_cond_for(op, crate::emit_util::is_unsigned(ty))
        {
            self.asm.alu_imm32(AluOp::Compare, Reg::Rax, value);
            self.asm.setcc(cond, Reg::Rax);
            self.asm.movzx8(Reg::Rax, Reg::Rax);
            return true;
        }
        let alu = match op {
            BinaryOp::Add => AluOp::Add,
            BinaryOp::Subtract => AluOp::Subtract,
            BinaryOp::BitAnd => AluOp::And,
            BinaryOp::BitOr => AluOp::Or,
            BinaryOp::BitXor => AluOp::Xor,
            BinaryOp::ShiftLeft => {
                let count = u8::try_from(value & 63).unwrap_or(0);
                self.asm.shift_imm8(Shift::Left, Reg::Rax, count);
                return true;
            }
            BinaryOp::ShiftRight => {
                let count = u8::try_from(value & 63).unwrap_or(0);
                let shift = if crate::emit_util::is_unsigned(ty) {
                    Shift::RightLogical
                } else {
                    Shift::RightArithmetic
                };
                self.asm.shift_imm8(shift, Reg::Rax, count);
                return true;
            }
            _ => return false,
        };
        self.asm.alu_imm32(alu, Reg::Rax, value);
        true
    }

    fn emit_float_binary(&mut self, op: BinaryOp) -> Result<(), BackendError> {
        let arithmetic = match op {
            BinaryOp::Add => FloatOp::Add,
            BinaryOp::Subtract => FloatOp::Subtract,
            BinaryOp::Multiply => FloatOp::Multiply,
            BinaryOp::Divide => FloatOp::Divide,
            BinaryOp::Remainder => {
                return Err(BackendError::new(
                    "float remainder is not supported by the native backend",
                ));
            }
            _ => {
                self.asm.movq_xmm(Xmm::X0, Reg::Rax);
                self.asm.movq_xmm(Xmm::X1, Reg::Rcx);
                self.emit_float_compare(op);
                return Ok(());
            }
        };
        self.asm.movq_xmm(Xmm::X0, Reg::Rax);
        self.asm.movq_xmm(Xmm::X1, Reg::Rcx);
        self.asm.alu_xmm(arithmetic, Xmm::X0, Xmm::X1);
        self.asm.movq_gp(Reg::Rax, Xmm::X0);
        Ok(())
    }

    fn emit_float_compare(&mut self, op: BinaryOp) {
        let (flipped, cond) = match op {
            BinaryOp::Equal => (false, Cond::Equal),
            BinaryOp::NotEqual => (false, Cond::NotEqual),
            BinaryOp::Less => (false, Cond::Below),
            BinaryOp::LessEqual => (false, Cond::BelowEqual),
            BinaryOp::Greater => (true, Cond::Below),
            _ => (true, Cond::BelowEqual),
        };
        if flipped {
            self.asm.alu_xmm(FloatOp::Compare, Xmm::X1, Xmm::X0);
        } else {
            self.asm.alu_xmm(FloatOp::Compare, Xmm::X0, Xmm::X1);
        }
        self.asm.setcc(cond, Reg::Rax);
        self.asm.movzx8(Reg::Rax, Reg::Rax);
        self.asm.setcc(
            if op == BinaryOp::NotEqual {
                Cond::Parity
            } else {
                Cond::NotParity
            },
            Reg::Rcx,
        );
        self.asm.movzx8(Reg::Rcx, Reg::Rcx);
        if op == BinaryOp::NotEqual {
            self.asm.alu_reg(AluOp::Or, Reg::Rax, Reg::Rcx);
        } else {
            self.asm.alu_reg(AluOp::And, Reg::Rax, Reg::Rcx);
        }
    }

    fn emit_compare(&mut self, cond: Cond) {
        self.asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rcx);
        self.asm.setcc(cond, Reg::Rax);
        self.asm.movzx8(Reg::Rax, Reg::Rax);
    }

    fn emit_logical(&mut self, op: AluOp) {
        for register in [Reg::Rax, Reg::Rcx] {
            self.asm.test(register, register);
            self.asm.setcc(Cond::NotEqual, register);
            self.asm.movzx8(register, register);
        }
        self.asm.alu_reg(op, Reg::Rax, Reg::Rcx);
    }

    pub(super) fn emit_unary(&mut self, op: UnaryOp, ty: &Ty) {
        if is_float(ty) && matches!(op, UnaryOp::Negate) {
            self.asm.mov_imm64(Reg::Rcx, 0x8000_0000_0000_0000);
            self.asm.alu_reg(AluOp::Xor, Reg::Rax, Reg::Rcx);
            return;
        }
        match op {
            UnaryOp::Negate => self.asm.neg(Reg::Rax),
            UnaryOp::Not => {
                self.asm.test(Reg::Rax, Reg::Rax);
                self.asm.setcc(Cond::Equal, Reg::Rax);
                self.asm.movzx8(Reg::Rax, Reg::Rax);
            }
            UnaryOp::BitNot => self.asm.not(Reg::Rax),
            UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => {}
        }
    }

    pub(super) fn emit_cast(&mut self, source: &Ty, target: &Ty) {
        if is_float(source) && is_float(target) {
            return;
        }
        if is_float(source) {
            if matches!(target, Ty::Bool) {
                self.asm.movq_xmm(Xmm::X0, Reg::Rax);
                self.asm.mov_imm64(Reg::Rcx, 0);
                self.asm.movq_xmm(Xmm::X1, Reg::Rcx);
                self.asm.alu_xmm(FloatOp::Compare, Xmm::X0, Xmm::X1);
                self.asm.setcc(Cond::NotEqual, Reg::Rax);
                self.asm.movzx8(Reg::Rax, Reg::Rax);
                return;
            }
            self.asm.movq_xmm(Xmm::X0, Reg::Rax);
            self.asm.cvttsd2si(Reg::Rax, Xmm::X0);
            self.truncate_int(target);
            return;
        }
        if is_float(target) {
            self.asm.cvtsi2sd(Xmm::X0, Reg::Rax);
            self.asm.movq_gp(Reg::Rax, Xmm::X0);
            return;
        }
        if matches!(target, Ty::Bool) {
            self.asm.test(Reg::Rax, Reg::Rax);
            self.asm.setcc(Cond::NotEqual, Reg::Rax);
            self.asm.movzx8(Reg::Rax, Reg::Rax);
            return;
        }
        self.truncate_int(target);
    }

    fn truncate_int(&mut self, target: &Ty) {
        let Some(bits) = int_bits(target) else {
            return;
        };
        if bits >= 64 {
            return;
        }
        if is_signed(target) {
            let shift = 64 - bits;
            self.asm.mov_imm64(Reg::Rcx, u64::from(shift));
            self.asm.shift_cl(Shift::Left, Reg::Rax);
            self.asm.shift_cl(Shift::RightArithmetic, Reg::Rax);
        } else {
            let mask = (1_u64 << bits).wrapping_sub(1);
            self.asm.mov_imm64(Reg::Rcx, mask);
            self.asm.alu_reg(AluOp::And, Reg::Rax, Reg::Rcx);
        }
    }
}

pub fn is_noop_cast(source: &Ty, target: &Ty) -> bool {
    if is_float(source) || is_float(target) || matches!(target, Ty::Bool) {
        return false;
    }
    int_bits(target).is_none_or(|bits| bits >= 64)
}

pub fn is_float(ty: &Ty) -> bool {
    matches!(ty, Ty::F32 | Ty::F64)
}

fn int_bits(ty: &Ty) -> Option<u32> {
    match ty {
        Ty::Int(kind) => Some(kind.bits()),
        _ => None,
    }
}

fn is_signed(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(kind) if kind.is_signed())
}
