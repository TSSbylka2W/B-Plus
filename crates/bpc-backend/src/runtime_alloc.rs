use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

pub fn emit_abort(asm: &mut Assembler, label: usize, message: usize, len: u64) {
    asm.bind(label);
    asm.mov_imm64(Reg::Rax, 1);
    asm.mov_imm64(Reg::Rdi, 2);
    asm.mov_imm_label(Reg::Rsi, message);
    asm.mov_imm64(Reg::Rdx, len);
    asm.syscall();
    asm.mov_imm64(Reg::Rdi, 134);
    asm.mov_imm64(Reg::Rax, 60);
    asm.syscall();
}

pub fn emit_alloc(asm: &mut Assembler, label: usize, state: usize) {
    let have = asm.label();
    let mapped = asm.label();
    let fail = asm.label();
    asm.bind(label);
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
    asm.mov_reg(Reg::Rax, Reg::Rdi);
    asm.alu_imm32(AluOp::Add, Reg::Rax, 63);
    asm.alu_imm32(AluOp::And, Reg::Rax, -64);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rax);
    asm.mov_imm_label(Reg::R11, state);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::R11);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::R11, 0));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, have);
    asm.mov_imm64(Reg::Rdi, 0);
    asm.mov_imm64(Reg::Rsi, 0x0400_0000);
    asm.mov_imm64(Reg::Rdx, 3);
    asm.mov_imm64(Reg::R10, 0x22);
    asm.mov_imm64(Reg::R8, u64::MAX);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_imm64(Reg::Rax, 9);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, mapped);
    asm.jump(fail);
    asm.bind(mapped);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.mov_imm64(Reg::Rdx, 0x0400_0000);
    asm.alu_reg(AluOp::Add, Reg::Rcx, Reg::Rdx);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, -16));
    asm.mov_mem_reg(Mem::new(Reg::R11, 0), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::R11, 8), Reg::Rcx);
    asm.bind(have);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::R11, 0));
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.mov_reg(Reg::Rdx, Reg::Rax);
    asm.alu_reg(AluOp::Add, Reg::Rdx, Reg::Rcx);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::R11, 8));
    asm.alu_reg(AluOp::Compare, Reg::Rdx, Reg::R8);
    asm.jump_if(Cond::Above, fail);
    asm.mov_mem_reg(Mem::new(Reg::R11, 0), Reg::Rdx);
    asm.leave();
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}

pub fn emit_read_byte(asm: &mut Assembler, label: usize) {
    let zero = asm.label();
    let ok = asm.label();
    asm.bind(label);
    asm.mov_reg(Reg::Rsi, Reg::Rdi);
    asm.mov_imm64(Reg::Rdi, 0);
    asm.mov_imm64(Reg::Rdx, 1);
    asm.mov_imm64(Reg::Rax, 0);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, zero);
    asm.jump_if(Cond::NotSign, ok);
    asm.jump(zero);
    asm.bind(ok);
    asm.mov_imm64(Reg::Rax, 1);
    asm.ret();
    asm.bind(zero);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}
