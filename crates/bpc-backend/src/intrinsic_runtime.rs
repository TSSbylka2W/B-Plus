use crate::x64::{AluOp, Assembler, Cond, Reg};

const I64_MAX: u64 = 9_223_372_036_854_775_807;
const I64_MIN: u64 = 9_223_372_036_854_775_808;

pub fn checked_add_value(asm: &mut Assembler, left: Reg, right: Reg) {
    asm.mov_reg(Reg::Rax, left);
    asm.alu_reg(AluOp::Add, Reg::Rax, right);
    asm.ret();
}

pub fn checked_add_ok(asm: &mut Assembler, left: Reg, right: Reg) {
    asm.mov_reg(Reg::Rax, left);
    asm.alu_reg(AluOp::Add, Reg::Rax, right);
    asm.setcc(Cond::NoOverflow, Reg::Rax);
    asm.movzx8(Reg::Rax, Reg::Rax);
    asm.ret();
}

pub fn checked_mul_value(asm: &mut Assembler, left: Reg, right: Reg) {
    asm.mov_reg(Reg::Rax, left);
    asm.imul(Reg::Rax, right);
    asm.ret();
}

pub fn checked_mul_ok(asm: &mut Assembler, left: Reg, right: Reg) {
    asm.mov_reg(Reg::Rax, left);
    asm.imul(Reg::Rax, right);
    asm.setcc(Cond::NoOverflow, Reg::Rax);
    asm.movzx8(Reg::Rax, Reg::Rax);
    asm.ret();
}

pub fn saturating_add(asm: &mut Assembler, left: Reg, right: Reg) {
    let done = asm.label();
    let positive = asm.label();
    asm.mov_reg(Reg::Rax, left);
    asm.alu_reg(AluOp::Add, Reg::Rax, right);
    asm.jump_if(Cond::NoOverflow, done);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Sign, positive);
    asm.mov_imm64(Reg::Rax, I64_MIN);
    asm.ret();
    asm.bind(positive);
    asm.mov_imm64(Reg::Rax, I64_MAX);
    asm.ret();
    asm.bind(done);
    asm.ret();
}

pub fn saturating_mul(asm: &mut Assembler, left: Reg, right: Reg) {
    let done = asm.label();
    let negative = asm.label();
    asm.mov_reg(Reg::Rax, left);
    asm.imul(Reg::Rax, right);
    asm.jump_if(Cond::NoOverflow, done);
    asm.mov_reg(Reg::R10, left);
    asm.alu_reg(AluOp::Xor, Reg::R10, right);
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Sign, negative);
    asm.mov_imm64(Reg::Rax, I64_MAX);
    asm.ret();
    asm.bind(negative);
    asm.mov_imm64(Reg::Rax, I64_MIN);
    asm.ret();
    asm.bind(done);
    asm.ret();
}
