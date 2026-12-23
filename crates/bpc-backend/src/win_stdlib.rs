use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

pub fn print_bool(asm: &mut Assembler, helper: usize, layout: &mut Layout) {
    let true_label = layout.string_label(asm, b"true\n");
    let false_label = layout.string_label(asm, b"false\n");
    let false_arm = asm.label();
    let write = asm.label();
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, false_arm);
    asm.lea_rip(Reg::Rcx, true_label);
    asm.mov_imm64(Reg::Rdx, 5);
    asm.jump(write);
    asm.bind(false_arm);
    asm.lea_rip(Reg::Rcx, false_label);
    asm.mov_imm64(Reg::Rdx, 6);
    asm.bind(write);
    asm.call_label(helper);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}

pub fn strlen(asm: &mut Assembler) {
    let loop_label = asm.label();
    let done = asm.label();
    asm.mov_reg(Reg::R8, Reg::Rcx);
    asm.mov_imm64(Reg::Rax, 0);
    asm.bind(loop_label);
    asm.movzx8_mem(Reg::R9, Mem::new(Reg::R8, 0));
    asm.test(Reg::R9, Reg::R9);
    asm.jump_if(Cond::Equal, done);
    asm.inc(Reg::R8);
    asm.inc(Reg::Rax);
    asm.jump(loop_label);
    asm.bind(done);
    asm.ret();
}

pub fn strcmp(asm: &mut Assembler) {
    let loop_label = asm.label();
    let same = asm.label();
    let less = asm.label();
    let equal_zero = asm.label();
    asm.bind(loop_label);
    asm.movzx8_mem(Reg::R8, Mem::new(Reg::Rcx, 0));
    asm.movzx8_mem(Reg::R9, Mem::new(Reg::Rdx, 0));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::Equal, same);
    asm.jump_if(Cond::Below, less);
    asm.mov_imm64(Reg::Rax, 1);
    asm.ret();
    asm.bind(less);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
    asm.bind(same);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Equal, equal_zero);
    asm.inc(Reg::Rcx);
    asm.inc(Reg::Rdx);
    asm.jump(loop_label);
    asm.bind(equal_zero);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn abs_i64(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rcx);
    asm.mov_reg(Reg::Rdx, Reg::Rcx);
    asm.neg(Reg::Rdx);
    asm.test(Reg::Rax, Reg::Rax);
    asm.cmov_sign(Reg::Rax, Reg::Rdx);
    asm.ret();
}

pub fn ctz_i64(asm: &mut Assembler) {
    let done = asm.label();
    asm.mov_imm64(Reg::Rax, 64);
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, done);
    asm.bsf(Reg::Rax, Reg::Rcx);
    asm.bind(done);
    asm.ret();
}

pub fn min_i64(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rcx);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rdx);
    asm.cmov(Cond::Greater, Reg::Rax, Reg::Rdx);
    asm.ret();
}

pub fn max_i64(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rcx);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rdx);
    asm.cmov(Cond::Less, Reg::Rax, Reg::Rdx);
    asm.ret();
}
