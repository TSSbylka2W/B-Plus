use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

pub fn print_bool(asm: &mut Assembler, layout: &mut Layout) {
    let true_label = layout.string_label(asm, b"true\n");
    let false_label = layout.string_label(asm, b"false\n");
    let false_arm = asm.label();
    let write = asm.label();
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Equal, false_arm);
    asm.mov_imm_label(Reg::Rsi, true_label);
    asm.mov_imm64(Reg::Rdx, 5);
    asm.jump(write);
    asm.bind(false_arm);
    asm.mov_imm_label(Reg::Rsi, false_label);
    asm.mov_imm64(Reg::Rdx, 6);
    asm.bind(write);
    asm.mov_imm64(Reg::Rax, 1);
    asm.mov_imm64(Reg::Rdi, 1);
    asm.syscall();
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn strlen(asm: &mut Assembler) {
    let loop_label = asm.label();
    let done = asm.label();
    asm.mov_reg(Reg::Rsi, Reg::Rdi);
    asm.mov_imm64(Reg::Rax, 0);
    asm.bind(loop_label);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::Rsi, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, done);
    asm.inc(Reg::Rsi);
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
    asm.movzx8_mem(Reg::R8, Mem::new(Reg::Rdi, 0));
    asm.movzx8_mem(Reg::R9, Mem::new(Reg::Rsi, 0));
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
    asm.inc(Reg::Rdi);
    asm.inc(Reg::Rsi);
    asm.jump(loop_label);
    asm.bind(equal_zero);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn abs_i64(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rdi);
    asm.mov_reg(Reg::Rdx, Reg::Rdi);
    asm.neg(Reg::Rdx);
    asm.test(Reg::Rax, Reg::Rax);
    asm.cmov_sign(Reg::Rax, Reg::Rdx);
    asm.ret();
}

pub fn ctz_i64(asm: &mut Assembler) {
    let done = asm.label();
    asm.mov_imm64(Reg::Rax, 64);
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Equal, done);
    asm.bsf(Reg::Rax, Reg::Rdi);
    asm.bind(done);
    asm.ret();
}

pub fn min_i64(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rdi);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rsi);
    asm.cmov(Cond::Greater, Reg::Rax, Reg::Rsi);
    asm.ret();
}

pub fn max_i64(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rdi);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rsi);
    asm.cmov(Cond::Less, Reg::Rax, Reg::Rsi);
    asm.ret();
}
