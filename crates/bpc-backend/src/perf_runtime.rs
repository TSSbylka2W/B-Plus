use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift};

pub fn taint_slice_checked(asm: &mut Assembler, offset: Reg, len: Reg, recv_len: Reg) {
    let fail = asm.label();
    asm.test(offset, offset);
    asm.jump_if(Cond::Less, fail);
    asm.test(len, len);
    asm.jump_if(Cond::Less, fail);
    asm.test(recv_len, recv_len);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R10, offset);
    asm.alu_reg(AluOp::Add, Reg::R10, len);
    asm.jump_if(Cond::Less, fail);
    asm.alu_reg(AluOp::Compare, Reg::R10, recv_len);
    asm.jump_if(Cond::Above, fail);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn monotonic_ms(asm: &mut Assembler) {
    let fail = asm.label();
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
    asm.mov_imm64(Reg::Rax, 228);
    asm.mov_imm64(Reg::Rdi, 1);
    asm.mov_reg(Reg::Rsi, Reg::Rsp);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rsp, 0));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rsp, 8));
    asm.mov_imm64(Reg::R10, 1000);
    asm.imul(Reg::R8, Reg::R10);
    asm.mov_reg(Reg::Rax, Reg::R9);
    asm.zero_reg(Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, 1_000_000);
    asm.div(Reg::Rcx);
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::R8);
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 32);
    asm.ret();
    asm.bind(fail);
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 32);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn pin_current_thread(asm: &mut Assembler, core: Reg) {
    let fail = asm.label();
    asm.mov_reg(Reg::Rcx, core);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 0);
    asm.jump_if(Cond::Less, fail);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 63);
    asm.jump_if(Cond::Above, fail);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 16);
    asm.mov_imm64(Reg::Rax, 1);
    asm.shift_cl(Shift::Left, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 0), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 203);
    asm.zero_reg(Reg::Rdi);
    asm.mov_imm64(Reg::Rsi, 8);
    asm.mov_reg(Reg::Rdx, Reg::Rsp);
    asm.syscall();
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 16);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}
