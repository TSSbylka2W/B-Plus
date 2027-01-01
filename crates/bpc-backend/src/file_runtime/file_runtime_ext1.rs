use super::{
    AluOp, Assembler, Cond, Mem, OPEN_APPEND, OPEN_WRITE, Reg, emit_open, epilogue, prologue,
    text_length,
};
pub fn write_file(asm: &mut Assembler, append: bool) {
    let flags = if append { OPEN_APPEND } else { OPEN_WRITE };
    let opened = asm.label();
    let loop_label = asm.label();
    let done = asm.label();
    let failed = asm.label();
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rsi);
    text_length(asm);
    emit_open(asm, flags);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, opened);
    asm.jump(fail_label);
    asm.bind(opened);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -40), 0);
    asm.bind(loop_label);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -24));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, -40));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::BelowEqual, done);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -32));
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, -16));
    asm.alu_reg(AluOp::Add, Reg::Rsi, Reg::R9);
    asm.mov_reg(Reg::Rdx, Reg::R8);
    asm.alu_reg(AluOp::Subtract, Reg::Rdx, Reg::R9);
    asm.mov_imm64(Reg::Rax, 1);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, failed);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, -40));
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::R9);
    asm.jump(loop_label);
    asm.bind(done);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -32));
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -40));
    epilogue(asm);
    asm.bind(failed);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -32));
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    asm.bind(fail_label);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    epilogue(asm);
}
