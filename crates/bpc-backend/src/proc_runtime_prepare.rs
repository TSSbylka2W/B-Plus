use crate::layout::Layout;
use crate::proc_runtime::{
    F_ARGS, F_ARGV, F_CMD, F_DASHC, F_ENVP, F_ENVPATH, F_PID, F_PIPE_R, F_PIPE_W, F_PIPEFDS,
    F_PROGRAM, F_SH, F_TMP1, F_TMP2,
};
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const SYS_CLOSE: u64 = 3;
const SYS_PIPE: u64 = 22;
const SYS_DUP2: u64 = 33;
const SYS_FORK: u64 = 57;
const SYS_EXECVE: u64 = 59;
const SYS_EXIT: u64 = 60;
const SYS_SETPGID: u64 = 109;

fn emit_len(asm: &mut Assembler, source_offset: i32, dest_offset: i32) {
    let scan = asm.label();
    let done = asm.label();
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, source_offset));
    asm.mov_imm64(Reg::R9, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R10, Mem::new(Reg::R8, 0));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, done);
    asm.inc(Reg::R8);
    asm.inc(Reg::R9);
    asm.jump(scan);
    asm.bind(done);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, dest_offset), Reg::R9);
}

fn emit_copy(asm: &mut Assembler, source_offset: i32, count_offset: i32) {
    let copy = asm.label();
    let done = asm.label();
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, source_offset));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, count_offset));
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

fn emit_close(asm: &mut Assembler, fd_offset: i32) {
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, fd_offset));
    asm.mov_imm64(Reg::Rax, SYS_CLOSE);
    asm.syscall();
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, fd_offset), -1);
}

pub(crate) fn prepare(asm: &mut Assembler, layout: &mut Layout, fail: usize) {
    let fork_fail = asm.label();
    let child = asm.label();
    let parent_done = asm.label();
    let child_halt = asm.label();
    let sh = layout.string_label(asm, b"/bin/sh");
    let dashc = layout.string_label(asm, b"-c");
    let envpath = layout.string_label(
        asm,
        b"PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
    );
    asm.lea_rip(Reg::Rax, sh);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_SH), Reg::Rax);
    asm.lea_rip(Reg::Rax, dashc);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_DASHC), Reg::Rax);
    asm.lea_rip(Reg::Rax, envpath);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_ENVPATH), Reg::Rax);

    emit_len(asm, F_PROGRAM, F_TMP1);
    emit_len(asm, F_ARGS, F_TMP2);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, F_TMP1));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_TMP2));
    asm.alu_reg(AluOp::Add, Reg::Rdi, Reg::R10);
    asm.alu_imm32(AluOp::Add, Reg::Rdi, 2);
    asm.call_label(layout.alloc());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_CMD), Reg::Rax);
    asm.mov_reg(Reg::Rdi, Reg::Rax);
    emit_copy(asm, F_PROGRAM, F_TMP1);
    asm.mov_imm64(Reg::Rax, u64::from(b' '));
    asm.mov_mem_reg8(Mem::new(Reg::Rdi, 0), Reg::Rax);
    asm.inc(Reg::Rdi);
    emit_copy(asm, F_ARGS, F_TMP2);
    asm.mov_mem_imm8(Mem::new(Reg::Rdi, 0), 0);

    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, F_SH));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_ARGV), Reg::Rax);
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, F_DASHC));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_ARGV + 8), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_CMD));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_ARGV + 16), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_ARGV + 24), 0);
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, F_ENVPATH));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_ENVP), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_ENVP + 8), 0);

    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_PIPEFDS), 0);
    asm.lea(Reg::Rdi, Mem::new(Reg::Rbp, F_PIPEFDS));
    asm.mov_imm64(Reg::Rax, SYS_PIPE);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, fail);
    asm.mov32_mem(Reg::R10, Mem::new(Reg::Rbp, F_PIPEFDS));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_PIPE_R), Reg::R10);
    asm.mov32_mem(Reg::R10, Mem::new(Reg::Rbp, F_PIPEFDS + 4));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_PIPE_W), Reg::R10);

    asm.mov_imm64(Reg::Rax, SYS_FORK);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, fork_fail);
    asm.jump_if(Cond::Equal, child);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_PID), Reg::Rax);
    emit_close(asm, F_PIPE_W);
    asm.jump(parent_done);

    asm.bind(fork_fail);
    emit_close(asm, F_PIPE_R);
    emit_close(asm, F_PIPE_W);
    asm.jump(fail);

    asm.bind(child);
    asm.mov_imm64(Reg::Rdi, 0);
    asm.mov_imm64(Reg::Rsi, 0);
    asm.mov_imm64(Reg::Rax, SYS_SETPGID);
    asm.syscall();
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, F_PIPE_W));
    asm.mov_imm64(Reg::Rsi, 1);
    asm.mov_imm64(Reg::Rax, SYS_DUP2);
    asm.syscall();
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, F_PIPE_W));
    asm.mov_imm64(Reg::Rsi, 2);
    asm.mov_imm64(Reg::Rax, SYS_DUP2);
    asm.syscall();
    emit_close(asm, F_PIPE_R);
    emit_close(asm, F_PIPE_W);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, F_SH));
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, F_ARGV));
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, F_ENVP));
    asm.mov_imm64(Reg::Rax, SYS_EXECVE);
    asm.syscall();
    asm.mov_imm64(Reg::Rdi, 127);
    asm.mov_imm64(Reg::Rax, SYS_EXIT);
    asm.syscall();
    asm.bind(child_halt);
    asm.jump(child_halt);

    asm.bind(parent_done);
}
