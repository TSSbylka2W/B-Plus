use crate::emit::Emitter;
use crate::error::BackendError;
use crate::text;
use crate::x64::{AluOp, Cond, Reg, Shift};
use bpc_mir::{MirConst, MirVReg};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{IntKind, Ty};

impl Emitter<'_> {
    pub(super) fn emit_const(
        &mut self,
        dest: MirVReg,
        value: &MirConst,
    ) -> Result<(), BackendError> {
        match value {
            MirConst::Int(value) => self.asm.mov_imm64(Reg::Rax, *value),
            MirConst::Null => self.asm.mov_imm64(Reg::Rax, 0),
            MirConst::Float(text) => {
                let bits = text
                    .parse::<f64>()
                    .map_err(|_| BackendError::new(format!("invalid float literal `{text}`")))?
                    .to_bits();
                self.asm.mov_imm64(Reg::Rax, bits);
            }
            MirConst::String(text)
            | MirConst::Char(text)
            | MirConst::Byte(text)
            | MirConst::ByteString(text) => {
                let decoded = text::decode(text);
                let label = self.layout.string_label(self.asm, decoded.as_bytes());
                self.asm.lea_rip(Reg::Rax, label);
            }
        }
        self.store(dest)
    }

    pub(super) fn emit_binary(&mut self, op: BinaryOp) {
        match op {
            BinaryOp::Add => self.asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx),
            BinaryOp::Subtract => self.asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::Rcx),
            BinaryOp::Multiply => self.asm.imul(Reg::Rax, Reg::Rcx),
            BinaryOp::Divide => {
                self.asm.cqo();
                self.asm.idiv(Reg::Rcx);
            }
            BinaryOp::Remainder => {
                self.asm.cqo();
                self.asm.idiv(Reg::Rcx);
                self.asm.mov_reg(Reg::Rax, Reg::Rdx);
            }
            BinaryOp::BitAnd => self.asm.alu_reg(AluOp::And, Reg::Rax, Reg::Rcx),
            BinaryOp::BitOr => self.asm.alu_reg(AluOp::Or, Reg::Rax, Reg::Rcx),
            BinaryOp::BitXor => self.asm.alu_reg(AluOp::Xor, Reg::Rax, Reg::Rcx),
            BinaryOp::ShiftLeft => self.asm.shift_cl(Shift::Left, Reg::Rax),
            BinaryOp::ShiftRight => self.asm.shift_cl(Shift::RightArithmetic, Reg::Rax),
            BinaryOp::Equal => self.emit_compare(Cond::Equal),
            BinaryOp::NotEqual => self.emit_compare(Cond::NotEqual),
            BinaryOp::Less => self.emit_compare(Cond::Less),
            BinaryOp::LessEqual => self.emit_compare(Cond::LessEqual),
            BinaryOp::Greater => self.emit_compare(Cond::Greater),
            BinaryOp::GreaterEqual => self.emit_compare(Cond::GreaterEqual),
            BinaryOp::LogicalAnd => self.emit_logical(AluOp::And),
            BinaryOp::LogicalOr => self.emit_logical(AluOp::Or),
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

    pub(super) fn emit_unary(&mut self, op: UnaryOp) {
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

    pub(super) fn emit_cast(&mut self, target: &Ty) {
        if matches!(target, Ty::Bool) {
            self.asm.test(Reg::Rax, Reg::Rax);
            self.asm.setcc(Cond::NotEqual, Reg::Rax);
            self.asm.movzx8(Reg::Rax, Reg::Rax);
            return;
        }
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

fn int_bits(ty: &Ty) -> Option<u32> {
    match ty {
        Ty::Int(IntKind::I8 | IntKind::U8) => Some(8),
        Ty::Int(IntKind::I16 | IntKind::U16) => Some(16),
        Ty::Int(IntKind::I32 | IntKind::U32) => Some(32),
        Ty::Int(IntKind::I64 | IntKind::U64) => Some(64),
        _ => None,
    }
}

fn is_signed(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Int(IntKind::I8 | IntKind::I16 | IntKind::I32 | IntKind::I64)
    )
}
