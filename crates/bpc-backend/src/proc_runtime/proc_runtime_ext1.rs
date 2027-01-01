use super::{
    AluOp, Assembler, Cond, EINTR_NEG, F_DEADLINE, F_EXIT, F_PID, F_PIPE_R, F_STATUS, F_TIMEDOUT,
    Mem, Reg, SYS_POLL, SYS_WAIT4, decode_status, emit_close, emit_deadline_check, emit_kill,
    emit_reap, now_ms,
};
pub fn emit_wait(asm: &mut Assembler, timeout_path: usize, cap_path: usize, wait_loop: usize) {
    let wait_retry = asm.label();
    let wait_done = asm.label();
    let finish = asm.label();

    asm.bind(wait_loop);
    emit_deadline_check(asm, timeout_path);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, F_PID));
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, F_STATUS));
    asm.mov_imm64(Reg::Rdx, 1);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_imm64(Reg::Rax, SYS_WAIT4);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EINTR_NEG);
    asm.jump_if(Cond::Equal, wait_loop);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, wait_retry);
    asm.jump_if(Cond::Less, wait_done);
    decode_status(asm);
    asm.jump(finish);

    asm.bind(wait_retry);
    now_ms(asm);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, F_DEADLINE));
    asm.alu_reg(AluOp::Subtract, Reg::R11, Reg::Rax);
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::LessEqual, timeout_path);
    asm.mov_imm64(Reg::Rdi, 0);
    asm.mov_imm64(Reg::Rsi, 0);
    asm.mov_reg(Reg::Rdx, Reg::R11);
    asm.mov_imm64(Reg::Rax, SYS_POLL);
    asm.syscall();
    asm.jump(wait_loop);

    asm.bind(timeout_path);
    emit_close(asm, F_PIPE_R);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_TIMEDOUT), 1);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_EXIT), -1);
    emit_kill(asm);
    emit_reap(asm);
    asm.jump(finish);

    asm.bind(cap_path);
    emit_close(asm, F_PIPE_R);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_EXIT), -1);
    emit_kill(asm);
    emit_reap(asm);

    asm.bind(wait_done);
    asm.bind(finish);
}
