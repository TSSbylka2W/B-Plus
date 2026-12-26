use crate::layout::Layout;
use crate::win_proc::{
    F_ARGS, F_DIGIT_END, F_EXIT, F_HREAD, F_OUTBUF, F_OUTLEN, F_PROGRAM, F_TIMEDOUT,
};
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

fn emit_copy(asm: &mut Assembler, source_frame: i32, count_frame: i32) {
    let copy = asm.label();
    let done = asm.label();
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, source_frame));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, count_frame));
    asm.bind(copy);
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, done);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::R8, 0));
    asm.mov_mem_reg8(Mem::new(Reg::Rdi, 0), Reg::R11);
    asm.inc(Reg::R8);
    asm.inc(Reg::Rdi);
    asm.dec(Reg::R10);
    asm.jump(copy);
    asm.bind(done);
}

pub(crate) fn build(asm: &mut Assembler, layout: &mut Layout, fail: usize) {
    let positive = asm.label();
    let digits = asm.label();
    let digits_done = asm.label();
    let sign_done = asm.label();
    let timed_zero = asm.label();
    let flag_ready = asm.label();

    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, F_EXIT));
    asm.mov_imm64(Reg::R9, 0);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::NotSign, positive);
    asm.neg(Reg::R8);
    asm.mov_imm64(Reg::R9, 1);
    asm.bind(positive);
    asm.lea(Reg::R10, Mem::new(Reg::Rbp, F_DIGIT_END));
    asm.mov_imm64(Reg::R11, 0);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::NotEqual, digits);
    asm.mov_imm64(Reg::Rax, u64::from(b'0'));
    asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rax);
    asm.dec(Reg::R10);
    asm.inc(Reg::R11);
    asm.jump(digits_done);
    asm.bind(digits);
    asm.mov_reg(Reg::Rax, Reg::R8);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::Rcx, 10);
    asm.div(Reg::Rcx);
    asm.alu_imm32(AluOp::Add, Reg::Rdx, i32::from(b'0'));
    asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rdx);
    asm.dec(Reg::R10);
    asm.inc(Reg::R11);
    asm.mov_reg(Reg::R8, Reg::Rax);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::NotEqual, digits);
    asm.bind(digits_done);
    asm.test(Reg::R9, Reg::R9);
    asm.jump_if(Cond::Equal, sign_done);
    asm.mov_imm64(Reg::Rax, u64::from(b'-'));
    asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rax);
    asm.dec(Reg::R10);
    asm.inc(Reg::R11);
    asm.bind(sign_done);

    asm.lea(Reg::Rax, Mem::new(Reg::R10, 1));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_PROGRAM), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_ARGS), Reg::R11);

    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_OUTLEN));
    asm.alu_reg(AluOp::Add, Reg::Rcx, Reg::R11);
    asm.alu_imm32(AluOp::Add, Reg::Rcx, 4);
    asm.call_label(layout.alloc());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_reg(Reg::Rdi, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_HREAD), Reg::Rax);

    emit_copy(asm, F_PROGRAM, F_ARGS);
    asm.mov_imm64(Reg::Rax, 10);
    asm.mov_mem_reg8(Mem::new(Reg::Rdi, 0), Reg::Rax);
    asm.inc(Reg::Rdi);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_TIMEDOUT));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, timed_zero);
    asm.mov_imm64(Reg::Rax, u64::from(b'1'));
    asm.jump(flag_ready);
    asm.bind(timed_zero);
    asm.mov_imm64(Reg::Rax, u64::from(b'0'));
    asm.bind(flag_ready);
    asm.mov_mem_reg8(Mem::new(Reg::Rdi, 0), Reg::Rax);
    asm.inc(Reg::Rdi);
    asm.mov_imm64(Reg::Rax, 10);
    asm.mov_mem_reg8(Mem::new(Reg::Rdi, 0), Reg::Rax);
    asm.inc(Reg::Rdi);

    emit_copy(asm, F_OUTBUF, F_OUTLEN);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg8(Mem::new(Reg::Rdi, 0), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_HREAD));
}
