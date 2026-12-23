use super::asm::Assembler;
use super::ops::{AluOp, Cond, Shift};
use super::reg::Reg;

impl Assembler {
    pub fn alu_reg(&mut self, op: AluOp, dest: Reg, source: Reg) {
        self.rex(source.code(), 0, dest.code());
        self.byte(op.opcode());
        self.modrm(3, source.code(), dest.code());
    }

    pub fn alu_reg32(&mut self, op: AluOp, dest: Reg, source: Reg) {
        self.rex_opt(false, source.code(), 0, dest.code());
        self.byte(op.opcode());
        self.modrm(3, source.code(), dest.code());
    }

    pub fn alu_imm32(&mut self, op: AluOp, dest: Reg, value: i32) {
        self.rex(0, 0, dest.code());
        self.byte(0x81);
        self.modrm(3, usize::from(op.digit()), dest.code());
        self.imm32(value);
    }

    pub fn bsf(&mut self, dest: Reg, source: Reg) {
        self.rex(dest.code(), 0, source.code());
        self.byte(0x0F);
        self.byte(0xBC);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn bsf32(&mut self, dest: Reg, source: Reg) {
        self.rex_opt(false, dest.code(), 0, source.code());
        self.byte(0x0F);
        self.byte(0xBC);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn imul(&mut self, dest: Reg, source: Reg) {
        self.rex(dest.code(), 0, source.code());
        self.byte(0x0F);
        self.byte(0xAF);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn div(&mut self, reg: Reg) {
        self.rex(0, 0, reg.code());
        self.byte(0xF7);
        self.modrm(3, 6, reg.code());
    }

    pub fn mul(&mut self, reg: Reg) {
        self.rex(0, 0, reg.code());
        self.byte(0xF7);
        self.modrm(3, 4, reg.code());
    }

    pub fn idiv(&mut self, reg: Reg) {
        self.rex(0, 0, reg.code());
        self.byte(0xF7);
        self.modrm(3, 7, reg.code());
    }

    pub fn neg(&mut self, reg: Reg) {
        self.rex(0, 0, reg.code());
        self.byte(0xF7);
        self.modrm(3, 3, reg.code());
    }

    pub fn not(&mut self, reg: Reg) {
        self.rex(0, 0, reg.code());
        self.byte(0xF7);
        self.modrm(3, 2, reg.code());
    }

    pub fn inc(&mut self, reg: Reg) {
        self.rex(0, 0, reg.code());
        self.byte(0xFF);
        self.modrm(3, 0, reg.code());
    }

    pub fn dec(&mut self, reg: Reg) {
        self.rex(0, 0, reg.code());
        self.byte(0xFF);
        self.modrm(3, 1, reg.code());
    }

    pub fn add_imm8(&mut self, reg: Reg, value: i8) {
        self.rex_byte(0, reg.code());
        self.byte(0x80);
        self.modrm(3, 0, reg.code());
        self.byte(value.cast_unsigned());
    }

    pub fn shift_cl(&mut self, shift: Shift, reg: Reg) {
        self.rex(0, 0, reg.code());
        self.byte(0xD3);
        self.modrm(3, usize::from(shift.digit()), reg.code());
    }

    pub fn shift_imm8(&mut self, shift: Shift, reg: Reg, count: u8) {
        self.rex(0, 0, reg.code());
        self.byte(0xC1);
        self.modrm(3, usize::from(shift.digit()), reg.code());
        self.byte(count);
    }

    pub fn test_imm32(&mut self, reg: Reg, value: i32) {
        self.rex(0, 0, reg.code());
        self.byte(0xF7);
        self.modrm(3, 0, reg.code());
        self.imm32(value);
    }

    pub fn cqo(&mut self) {
        self.bytes.extend_from_slice(&[0x48, 0x99]);
    }

    pub fn test(&mut self, left: Reg, right: Reg) {
        self.rex(right.code(), 0, left.code());
        self.byte(0x85);
        self.modrm(3, right.code(), left.code());
    }

    pub fn test32(&mut self, left: Reg, right: Reg) {
        self.rex_opt(false, right.code(), 0, left.code());
        self.byte(0x85);
        self.modrm(3, right.code(), left.code());
    }

    pub fn setcc(&mut self, cond: Cond, reg: Reg) {
        self.byte(0x40 | u8::from(reg.high()));
        self.byte(0x0F);
        self.byte(0x90 | cond.code());
        self.modrm(3, 0, reg.code());
    }

    pub fn cmov(&mut self, cond: Cond, dest: Reg, source: Reg) {
        self.rex(dest.code(), 0, source.code());
        self.byte(0x0F);
        self.byte(0x40 | cond.code());
        self.modrm(3, dest.code(), source.code());
    }

    pub fn cmov_sign(&mut self, dest: Reg, source: Reg) {
        self.rex(dest.code(), 0, source.code());
        self.byte(0x0F);
        self.byte(0x48);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn movzx8(&mut self, dest: Reg, source: Reg) {
        self.rex(dest.code(), 0, source.code());
        self.byte(0x0F);
        self.byte(0xB6);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn push(&mut self, reg: Reg) {
        if reg.high() {
            self.byte(0x41);
        }
        let low = low(reg);
        self.byte(0x50 | low);
    }

    pub fn pop(&mut self, reg: Reg) {
        if reg.high() {
            self.byte(0x41);
        }
        let low = low(reg);
        self.byte(0x58 | low);
    }

    pub fn ret(&mut self) {
        self.byte(0xC3);
    }

    pub fn leave(&mut self) {
        self.byte(0xC9);
    }

    pub fn ud2(&mut self) {
        self.bytes.extend_from_slice(&[0x0F, 0x0B]);
    }

    pub fn syscall(&mut self) {
        self.bytes.extend_from_slice(&[0x0F, 0x05]);
    }

    pub fn jump(&mut self, label: usize) {
        self.byte(0xE9);
        self.rel32.push((self.bytes.len(), label, 0));
        self.imm32(0);
    }

    pub fn jump_if(&mut self, cond: Cond, label: usize) {
        self.byte(0x0F);
        self.byte(0x80 | cond.code());
        self.rel32.push((self.bytes.len(), label, 0));
        self.imm32(0);
    }

    pub fn call_label(&mut self, label: usize) {
        self.byte(0xE8);
        self.rel32.push((self.bytes.len(), label, 0));
        self.imm32(0);
    }

    pub fn call_reg(&mut self, reg: Reg) {
        if reg.high() {
            self.byte(0x41);
        }
        self.byte(0xFF);
        self.modrm(3, 2, reg.code());
    }

    pub fn call_import(&mut self, label: usize) {
        self.byte(0xFF);
        self.byte(0x15);
        self.rel32.push((self.bytes.len(), label, 0));
        self.imm32(0);
    }
}

fn low(reg: Reg) -> u8 {
    u8::try_from(reg.code() & 7).unwrap_or_default()
}
