use crate::emit::Emitter;
use crate::magic::{self, Division};
use crate::x64::{AluOp, Cond, Reg, Shift};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

impl Emitter<'_> {
    pub(super) fn emit_bare_division(&mut self, remainder: bool, unsigned: bool) {
        if unsigned {
            self.asm.mov_imm64(Reg::Rdx, 0);
            self.asm.div(Reg::Rcx);
        } else {
            self.asm.cqo();
            self.asm.idiv(Reg::Rcx);
        }
        if remainder {
            self.asm.mov_reg(Reg::Rax, Reg::Rdx);
        }
    }

    pub(super) fn emit_runtime_division(&mut self, remainder: bool, unsigned: bool) {
        let nonzero = self.asm.label();
        let regular = self.asm.label();
        let done = self.asm.label();
        self.asm.test(Reg::Rcx, Reg::Rcx);
        self.asm.jump_if(Cond::NotEqual, nonzero);
        let abort = self.layout.arith();
        self.asm.call_label(abort);
        self.asm.bind(nonzero);
        if !unsigned {
            self.asm.mov_imm64(Reg::R10, i64::MIN.cast_unsigned());
            self.asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R10);
            self.asm.jump_if(Cond::NotEqual, regular);
            self.asm.alu_imm32(AluOp::Compare, Reg::Rcx, -1);
            self.asm.jump_if(Cond::NotEqual, regular);
            if remainder {
                self.asm.mov_imm64(Reg::Rax, 0);
            } else {
                self.asm.mov_imm64(Reg::Rax, i64::MIN.cast_unsigned());
            }
            self.asm.jump(done);
        }
        self.asm.bind(regular);
        if unsigned {
            self.asm.mov_imm64(Reg::Rdx, 0);
            self.asm.div(Reg::Rcx);
        } else {
            self.asm.cqo();
            self.asm.idiv(Reg::Rcx);
        }
        if remainder {
            self.asm.mov_reg(Reg::Rax, Reg::Rdx);
        }
        self.asm.bind(done);
    }

    pub(super) fn emit_binary_instr(
        &mut self,
        dest: bpc_mir::MirVReg,
        op: BinaryOp,
        left: bpc_mir::MirVReg,
        right: bpc_mir::MirVReg,
    ) -> Result<(), crate::error::BackendError> {
        let ty = self.vreg_ty(left);
        if self.emit_binary_fast(dest, op, left, right, &ty) {
            self.set_const(dest, None);
            return Ok(());
        }
        let known = self.known_const(right);
        let bare_division = matches!(op, BinaryOp::Divide | BinaryOp::Remainder)
            && !crate::emit_proof::division_checks_required(
                self.range_of(left),
                self.range_of(right),
            );
        self.load(left)?;
        let mut handled = matches!(op, BinaryOp::Divide | BinaryOp::Remainder)
            && self.emit_const_division(op, known, left, &ty);
        if !handled
            && let Some(value) = known
            && let Ok(immediate) = i32::try_from(value)
        {
            handled = self.emit_binary_imm(op, immediate, &ty);
        }
        if !handled {
            self.load_into(right, Reg::Rcx)?;
            self.emit_binary(op, &ty, bare_division)?;
        }
        self.set_const(dest, None);
        self.store(dest)
    }

    pub(super) fn emit_const_division(
        &mut self,
        op: BinaryOp,
        divisor: Option<i64>,
        left: bpc_mir::MirVReg,
        ty: &Ty,
    ) -> bool {
        let Some(value) = divisor else {
            return false;
        };
        let Some(division) = magic::plan(value) else {
            return false;
        };
        let unsigned = crate::emit_util::is_unsigned(ty);
        let nonneg = value > 0 && (unsigned || self.nonneg.get(left.index()).copied().unwrap_or(false));
        if nonneg {
            return self.emit_nonneg_const_division(op == BinaryOp::Remainder, value, division);
        }
        let remainder = op == BinaryOp::Remainder;
        match division {
            Division::One => {
                if remainder {
                    self.asm.mov_imm64(Reg::Rax, 0);
                }
            }
            Division::Shift(shift) => {
                if remainder {
                    self.asm.mov_reg(Reg::R11, Reg::Rax);
                }
                self.asm.mov_reg(Reg::Rdx, Reg::Rax);
                self.asm.mov_imm64(Reg::Rcx, 63);
                self.asm.shift_cl(Shift::RightArithmetic, Reg::Rdx);
                let mask = (1u64 << shift) - 1;
                self.asm.mov_imm64(Reg::R10, mask);
                self.asm.alu_reg(AluOp::And, Reg::Rdx, Reg::R10);
                self.asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rdx);
                self.asm.mov_imm64(Reg::Rcx, u64::from(shift));
                self.asm.shift_cl(Shift::RightArithmetic, Reg::Rax);
                if remainder {
                    self.asm.mov_imm64(Reg::Rcx, value.cast_unsigned());
                    self.asm.imul(Reg::Rax, Reg::Rcx);
                    self.asm.alu_reg(AluOp::Subtract, Reg::R11, Reg::Rax);
                    self.asm.mov_reg(Reg::Rax, Reg::R11);
                }
            }
            Division::Magic { magic, shift } => {
                self.asm.mov_reg(Reg::R10, Reg::Rax);
                self.asm.mov_reg(Reg::R11, Reg::Rax);
                self.asm.mov_imm64(Reg::Rcx, 63);
                self.asm.shift_cl(Shift::RightArithmetic, Reg::R11);
                self.asm.alu_reg(AluOp::Xor, Reg::Rax, Reg::R11);
                self.asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::R11);
                self.asm.mov_imm64(Reg::Rcx, magic);
                self.asm.mul(Reg::Rcx);
                self.asm.mov_reg(Reg::Rax, Reg::R10);
                self.asm.alu_reg(AluOp::Xor, Reg::Rax, Reg::R11);
                self.asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::R11);
                self.asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::Rdx);
                self.asm.mov_imm64(Reg::Rcx, 1);
                self.asm.shift_cl(Shift::RightLogical, Reg::Rax);
                self.asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rdx);
                if shift > 0 {
                    self.asm.mov_imm64(Reg::Rcx, u64::from(shift));
                    self.asm.shift_cl(Shift::RightLogical, Reg::Rax);
                }
                self.asm.alu_reg(AluOp::Xor, Reg::Rax, Reg::R11);
                self.asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::R11);
                if remainder {
                    self.asm.mov_imm64(Reg::Rcx, value.cast_unsigned());
                    self.asm.imul(Reg::Rax, Reg::Rcx);
                    self.asm.alu_reg(AluOp::Subtract, Reg::R10, Reg::Rax);
                    self.asm.mov_reg(Reg::Rax, Reg::R10);
                }
            }
        }
        true
    }

    fn emit_nonneg_const_division(
        &mut self,
        remainder: bool,
        value: i64,
        division: Division,
    ) -> bool {
        match division {
            Division::One => {
                if remainder {
                    self.asm.mov_imm64(Reg::Rax, 0);
                }
            }
            Division::Shift(shift) => {
                if remainder {
                    let mask = (1u64 << shift) - 1;
                    self.asm.mov_imm64(Reg::R10, mask);
                    self.asm.alu_reg(AluOp::And, Reg::Rax, Reg::R10);
                } else {
                    self.asm.mov_imm64(Reg::Rcx, u64::from(shift));
                    self.asm.shift_cl(Shift::RightLogical, Reg::Rax);
                }
            }
            Division::Magic { magic, shift } => {
                self.asm.mov_reg(Reg::R10, Reg::Rax);
                self.asm.mov_imm64(Reg::Rcx, magic);
                self.asm.mul(Reg::Rcx);
                self.asm.mov_reg(Reg::Rax, Reg::R10);
                self.asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::Rdx);
                self.asm.mov_imm64(Reg::Rcx, 1);
                self.asm.shift_cl(Shift::RightLogical, Reg::Rax);
                self.asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rdx);
                if shift > 0 {
                    self.asm.mov_imm64(Reg::Rcx, u64::from(shift));
                    self.asm.shift_cl(Shift::RightLogical, Reg::Rax);
                }
                if remainder {
                    self.asm.mov_imm64(Reg::Rcx, value.cast_unsigned());
                    self.asm.imul(Reg::Rax, Reg::Rcx);
                    self.asm.alu_reg(AluOp::Subtract, Reg::R10, Reg::Rax);
                    self.asm.mov_reg(Reg::Rax, Reg::R10);
                }
            }
        }
        true
    }
}
