use crate::emit::Emitter;
use crate::x64::{AluOp, Cond, Mem, Reg, Shift};
use bpc_mir::MirVReg;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

const SHIFT_MASK: i64 = 63;

impl Emitter<'_> {
    pub(super) fn plain_alloc_source(&self, reg: MirVReg) -> Option<Reg> {
        if self.desc_of(reg).is_some() || self.known_const(reg).is_some() {
            return None;
        }
        self.alloc_regs.get(reg.index()).copied().flatten()
    }

    pub(super) fn plain_const(&self, reg: MirVReg) -> Option<i64> {
        if self.desc_of(reg).is_some() {
            return None;
        }
        self.known_const(reg)
    }

    pub(super) fn emit_binary_fast(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
    ) -> bool {
        if crate::emit_expr::is_float(ty) || matches!(op, BinaryOp::Divide | BinaryOp::Remainder) {
            return false;
        }
        let Some(dest_reg) = self.alloc_regs.get(dest.index()).copied().flatten() else {
            return false;
        };
        if let Some(cond) = crate::emit_opt::compare_cond_for(op, crate::emit_util::is_unsigned(ty))
        {
            return self.emit_compare_fast(dest_reg, cond, left, right);
        }
        self.emit_alu_fast(dest_reg, op, left, right, ty)
    }

    fn emit_compare_fast(
        &mut self,
        dest_reg: Reg,
        cond: Cond,
        left: MirVReg,
        right: MirVReg,
    ) -> bool {
        let Some(left_reg) = self.plain_alloc_source(left) else {
            return false;
        };
        if let Some(right_reg) = self.plain_alloc_source(right) {
            self.asm.alu_reg(AluOp::Compare, left_reg, right_reg);
        } else if let Some(value) = self.plain_const(right)
            && let Ok(immediate) = i32::try_from(value)
        {
            self.asm.alu_imm32(AluOp::Compare, left_reg, immediate);
        } else {
            return false;
        }
        self.asm.setcc(cond, dest_reg);
        self.asm.movzx8(dest_reg, dest_reg);
        true
    }

    fn emit_alu_fast(
        &mut self,
        dest_reg: Reg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
    ) -> bool {
        if let Some(alu) = alu_operation(op) {
            return self.emit_alu_reg_fast(dest_reg, alu, op, left, right);
        }
        match op {
            BinaryOp::Multiply => self.emit_multiply_fast(dest_reg, left, right),
            BinaryOp::ShiftLeft => self.emit_shift_fast(dest_reg, Shift::Left, left, right),
            BinaryOp::ShiftRight => {
                let shift = if crate::emit_util::is_unsigned(ty) {
                    Shift::RightLogical
                } else {
                    Shift::RightArithmetic
                };
                self.emit_shift_fast(dest_reg, shift, left, right)
            }
            _ => false,
        }
    }

    fn emit_alu_reg_fast(
        &mut self,
        dest_reg: Reg,
        alu: AluOp,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
    ) -> bool {
        let left_source = self.plain_alloc_source(left);
        let right_source = self.plain_alloc_source(right);
        if let Some(left_reg) = left_source {
            if let Some(right_reg) = right_source {
                return self.emit_alu_reg_reg_fast(dest_reg, alu, op, left_reg, right_reg);
            }
            if let Some(value) = self.plain_const(right)
                && let Ok(immediate) = i32::try_from(value)
            {
                if dest_reg != left_reg {
                    self.asm.mov_reg(dest_reg, left_reg);
                }
                self.asm.alu_imm32(alu, dest_reg, immediate);
                return true;
            }
            return false;
        }
        let Some(value) = self.plain_const(left) else {
            return false;
        };
        let Some(right_reg) = right_source else {
            return false;
        };
        if !is_commutative(op) || dest_reg == right_reg {
            return false;
        }
        self.asm.mov_imm64(dest_reg, value.cast_unsigned());
        self.asm.alu_reg(alu, dest_reg, right_reg);
        true
    }

    fn emit_alu_reg_reg_fast(
        &mut self,
        dest_reg: Reg,
        alu: AluOp,
        op: BinaryOp,
        left_reg: Reg,
        right_reg: Reg,
    ) -> bool {
        if dest_reg == right_reg {
            if !is_commutative(op) {
                return false;
            }
            if left_reg != dest_reg {
                self.asm.alu_reg(alu, dest_reg, left_reg);
            }
            return true;
        }
        if dest_reg != left_reg {
            self.asm.mov_reg(dest_reg, left_reg);
        }
        self.asm.alu_reg(alu, dest_reg, right_reg);
        true
    }

    fn emit_multiply_fast(&mut self, dest_reg: Reg, left: MirVReg, right: MirVReg) -> bool {
        let left_source = self.plain_alloc_source(left);
        let right_source = self.plain_alloc_source(right);
        if let (Some(left_reg), Some(right_reg)) = (left_source, right_source) {
            if dest_reg == left_reg {
                self.asm.imul(dest_reg, right_reg);
            } else if dest_reg == right_reg {
                self.asm.imul(dest_reg, left_reg);
            } else {
                self.asm.mov_reg(dest_reg, left_reg);
                self.asm.imul(dest_reg, right_reg);
            }
            return true;
        }
        let (source_reg, value) = if let Some(left_reg) = left_source {
            let Some(value) = self.plain_const(right) else {
                return false;
            };
            (left_reg, value)
        } else {
            let (Some(right_reg), Some(value)) = (right_source, self.plain_const(left)) else {
                return false;
            };
            (right_reg, value)
        };
        self.emit_multiply_constant(dest_reg, source_reg, value)
    }

    fn emit_multiply_constant(&mut self, dest_reg: Reg, source_reg: Reg, value: i64) -> bool {
        if let Some(shift) = power_of_two_factor(value) {
            if dest_reg != source_reg {
                self.asm.mov_reg(dest_reg, source_reg);
            }
            self.asm.shift_imm8(Shift::Left, dest_reg, shift);
            return true;
        }
        if let Some(scale) = small_factor(value) {
            let index = if dest_reg == source_reg {
                dest_reg
            } else {
                source_reg
            };
            self.asm
                .lea(dest_reg, Mem::with_scaled_index(index, index, 0, scale));
            return true;
        }
        false
    }

    fn emit_shift_fast(
        &mut self,
        dest_reg: Reg,
        shift: Shift,
        left: MirVReg,
        right: MirVReg,
    ) -> bool {
        let Some(left_reg) = self.plain_alloc_source(left) else {
            return false;
        };
        let Some(value) = self.plain_const(right) else {
            return false;
        };
        if dest_reg != left_reg {
            self.asm.mov_reg(dest_reg, left_reg);
        }
        let count = u8::try_from(value & SHIFT_MASK).unwrap_or(0);
        self.asm.shift_imm8(shift, dest_reg, count);
        true
    }
}

fn alu_operation(op: BinaryOp) -> Option<AluOp> {
    match op {
        BinaryOp::Add => Some(AluOp::Add),
        BinaryOp::Subtract => Some(AluOp::Subtract),
        BinaryOp::BitAnd => Some(AluOp::And),
        BinaryOp::BitOr => Some(AluOp::Or),
        BinaryOp::BitXor => Some(AluOp::Xor),
        _ => None,
    }
}

fn is_commutative(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Add | BinaryOp::Multiply | BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor
    )
}

fn power_of_two_factor(value: i64) -> Option<u8> {
    if value <= 0 {
        return None;
    }
    let magnitude = value.cast_unsigned();
    if !magnitude.is_power_of_two() {
        return None;
    }
    u8::try_from(magnitude.trailing_zeros()).ok()
}

fn small_factor(value: i64) -> Option<u8> {
    match value {
        3 => Some(2),
        5 => Some(4),
        9 => Some(8),
        _ => None,
    }
}
