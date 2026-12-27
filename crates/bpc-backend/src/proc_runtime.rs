use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift};

pub const FRAME: i32 = 384;
pub const F_PROGRAM: i32 = -8;
pub const F_ARGS: i32 = -16;
pub const F_TIMEOUT: i32 = -24;
pub const F_PIPE_R: i32 = -32;
pub const F_PIPE_W: i32 = -40;
pub const F_PID: i32 = -48;
pub const F_OUTBUF: i32 = -56;
pub const F_OUTLEN: i32 = -64;
pub const F_EXIT: i32 = -72;
pub const F_TIMEDOUT: i32 = -80;
pub const F_DEADLINE: i32 = -88;
pub const F_STATUS: i32 = -96;
pub const F_TMP1: i32 = -104;
pub const F_TMP2: i32 = -112;
pub const F_CMD: i32 = -120;
pub const F_SH: i32 = -128;
pub const F_DASHC: i32 = -136;
pub const F_ENVPATH: i32 = -144;
pub const F_ARGV: i32 = -176;
pub const F_ENVP: i32 = -192;
pub const F_PIPEFDS: i32 = -200;
pub const F_POLLFDS: i32 = -208;
pub const F_TIMESPEC: i32 = -224;
pub const F_DIGIT_END: i32 = -240;

const SYS_READ: u64 = 0;
const SYS_CLOSE: u64 = 3;
const SYS_POLL: u64 = 7;
const SYS_CLOCK_GETTIME: u64 = 228;
const SYS_KILL: u64 = 62;
const SYS_WAIT4: u64 = 61;
const CAP: u64 = 1024 * 1024;
const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const MAX_TIMEOUT_MS: u64 = 600_000;
const MAX_TIMEOUT_MS_I32: i32 = 600_000;
const MONOTONIC: u64 = 1;
const POLLIN: u64 = 1;
const SIGKILL: u64 = 9;
const EINTR_NEG: i32 = -4;
const POLLHUP: u64 = 0x10;
const POLLERR: u64 = 0x08;

fn emit_close(asm: &mut Assembler, fd_offset: i32) {
    let skip = asm.label();
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, fd_offset));
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Less, skip);
    asm.mov_imm64(Reg::Rax, SYS_CLOSE);
    asm.syscall();
    asm.bind(skip);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, fd_offset), -1);
}

fn emit_kill(asm: &mut Assembler) {
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_PID));
    asm.neg(Reg::R10);
    asm.mov_reg(Reg::Rdi, Reg::R10);
    asm.mov_imm64(Reg::Rsi, SIGKILL);
    asm.mov_imm64(Reg::Rax, SYS_KILL);
    asm.syscall();
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, F_PID));
    asm.mov_imm64(Reg::Rsi, SIGKILL);
    asm.mov_imm64(Reg::Rax, SYS_KILL);
    asm.syscall();
}

fn emit_reap(asm: &mut Assembler) {
    let retry = asm.label();
    asm.bind(retry);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, F_PID));
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, F_STATUS));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_imm64(Reg::Rax, SYS_WAIT4);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EINTR_NEG);
    asm.jump_if(Cond::Equal, retry);
}

fn now_ms(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rdi, MONOTONIC);
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, F_TIMESPEC));
    asm.mov_imm64(Reg::Rax, SYS_CLOCK_GETTIME);
    asm.syscall();
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_TIMESPEC));
    asm.mov_imm64(Reg::R10, 1000);
    asm.imul(Reg::Rax, Reg::R10);
    asm.mov_reg(Reg::R11, Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_TIMESPEC + 8));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::Rcx, 1_000_000);
    asm.div(Reg::Rcx);
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::R11);
}

fn decode_status(asm: &mut Assembler) {
    let signaled = asm.label();
    let done = asm.label();
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_STATUS));
    asm.mov_reg(Reg::R10, Reg::Rax);
    asm.alu_imm32(AluOp::And, Reg::R10, 0x7f);
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::NotEqual, signaled);
    asm.alu_imm32(AluOp::And, Reg::Rax, 0xff00);
    asm.shift_imm8(Shift::RightLogical, Reg::Rax, 8);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_EXIT), Reg::Rax);
    asm.jump(done);
    asm.bind(signaled);
    asm.mov_reg(Reg::Rax, Reg::R10);
    asm.alu_imm32(AluOp::Add, Reg::Rax, 128);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_EXIT), Reg::Rax);
    asm.bind(done);
}

fn emit_deadline_check(asm: &mut Assembler, timeout_path: usize) {
    now_ms(asm);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_DEADLINE));
    asm.alu_reg(AluOp::Compare, Reg::R10, Reg::Rax);
    asm.jump_if(Cond::LessEqual, timeout_path);
}

fn emit_setup(asm: &mut Assembler, layout: &mut Layout, fail: usize) {
    let default_timeout = asm.label();
    let clamp_timeout = asm.label();
    let timeout_ok = asm.label();

    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_PROGRAM), Reg::Rsi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_ARGS), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_TIMEOUT), Reg::Rcx);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_PIPE_R), -1);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_PIPE_W), -1);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_OUTLEN), 0);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_TIMEDOUT), 0);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_EXIT), -1);

    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_TIMEOUT));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, default_timeout);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, MAX_TIMEOUT_MS_I32);
    asm.jump_if(Cond::Greater, clamp_timeout);
    asm.jump(timeout_ok);
    asm.bind(default_timeout);
    asm.mov_imm64(Reg::Rax, DEFAULT_TIMEOUT_MS);
    asm.jump(timeout_ok);
    asm.bind(clamp_timeout);
    asm.mov_imm64(Reg::Rax, MAX_TIMEOUT_MS);
    asm.bind(timeout_ok);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_TIMEOUT), Reg::Rax);

    asm.mov_imm64(Reg::Rdi, CAP);
    asm.call_label(layout.alloc());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_OUTBUF), Reg::Rax);

    crate::proc_runtime_prepare::prepare(asm, layout, fail);

    now_ms(asm);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_TIMEOUT));
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_DEADLINE), Reg::Rax);
}

pub fn emit(asm: &mut Assembler, layout: &mut Layout) {
    let fail_message = layout.string_label(asm, b"-1\n0\nfailed to start process");
    let fail = asm.label();
    let poll_loop = asm.label();
    let poll_ready = asm.label();
    let poll_retry = asm.label();
    let timeout_path = asm.label();
    let cap_path = asm.label();
    let wait_loop = asm.label();
    let read_eof = asm.label();
    emit_setup(asm, layout, fail);

    asm.bind(poll_loop);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_PIPE_R));
    asm.mov_mem_reg32(Mem::new(Reg::Rbp, F_POLLFDS), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_POLLFDS + 4), 1);
    emit_deadline_check(asm, timeout_path);
    asm.mov_reg(Reg::R10, Reg::Rax);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, F_DEADLINE));
    asm.alu_reg(AluOp::Subtract, Reg::R11, Reg::R10);
    asm.lea(Reg::Rdi, Mem::new(Reg::Rbp, F_POLLFDS));
    asm.mov_imm64(Reg::Rsi, 1);
    asm.mov_reg(Reg::Rdx, Reg::R11);
    asm.mov_imm64(Reg::Rax, SYS_POLL);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Greater, poll_ready);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EINTR_NEG);
    asm.jump_if(Cond::Equal, poll_loop);
    asm.jump(timeout_path);

    asm.bind(poll_ready);
    asm.mov_imm64(Reg::R11, POLLIN | POLLHUP | POLLERR);
    asm.movzx16_mem(Reg::R10, Mem::new(Reg::Rbp, F_POLLFDS + 6));
    asm.alu_reg(AluOp::And, Reg::R10, Reg::R11);
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, poll_retry);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, F_PIPE_R));
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, F_OUTBUF));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_OUTLEN));
    asm.alu_reg(AluOp::Add, Reg::Rsi, Reg::R10);
    asm.mov_imm64(Reg::Rdx, CAP);
    asm.alu_reg(AluOp::Subtract, Reg::Rdx, Reg::R10);
    asm.mov_imm64(Reg::Rax, SYS_READ);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EINTR_NEG);
    asm.jump_if(Cond::Equal, poll_retry);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, read_eof);
    asm.jump_if(Cond::Less, read_eof);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_OUTLEN));
    asm.alu_reg(AluOp::Add, Reg::R10, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_OUTLEN), Reg::R10);
    asm.mov_imm64(Reg::R11, CAP);
    asm.alu_reg(AluOp::Compare, Reg::R10, Reg::R11);
    asm.jump_if(Cond::Below, poll_loop);
    asm.jump(cap_path);

    asm.bind(read_eof);
    emit_close(asm, F_PIPE_R);
    asm.jump(wait_loop);
    asm.bind(poll_retry);
    asm.jump(poll_loop);
    emit_wait(asm, timeout_path, cap_path, wait_loop);

    crate::proc_runtime_result::build(asm, layout, fail);
    asm.leave();
    asm.ret();
    asm.bind(fail);
    asm.lea_rip(Reg::Rax, fail_message);
    asm.leave();
    asm.ret();
}

fn emit_wait(asm: &mut Assembler, timeout_path: usize, cap_path: usize, wait_loop: usize) {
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
