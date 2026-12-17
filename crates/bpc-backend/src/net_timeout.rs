use crate::net_runtime::{build_sockaddr, check_port, epilogue, fail, set_nodelay, socket_fd};
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME: i32 = 128;
const SAVED_TIMEOUT: i32 = -48;
const SAVED_FD: i32 = -56;
const SAVED_NEW: i32 = -64;
const POLL_FD: i32 = -80;
const TIME_VAL: i32 = -96;
const OPT_LEN: i32 = -100;
const OPT_VALUE: i32 = -104;
const MAX_TIMEOUT_MS: i32 = 600_000;
const POLLIN: i32 = 1;
const POLLOUT: i32 = 4;
const SO_RCVTIMEO: u64 = 20;
const SO_ERROR: u64 = 4;
const EINTR_NEG: i32 = -4;
const EAGAIN_NEG: i32 = -11;
const EINPROGRESS_NEG: i32 = -115;

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

fn set_nonblocking(asm: &mut Assembler, fd_slot: i32, enable: bool, fail_label: usize) {
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, fd_slot));
    asm.mov_imm64(Reg::Rsi, 3);
    asm.zero_reg(Reg::Rdx);
    asm.mov_imm64(Reg::Rax, 72);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, fail_label);
    asm.mov_reg(Reg::R8, Reg::Rax);
    if enable {
        asm.alu_imm32(AluOp::Or, Reg::R8, 0x800);
    } else {
        asm.mov_imm64(Reg::R10, 0x800);
        asm.not(Reg::R10);
        asm.alu_reg(AluOp::And, Reg::R8, Reg::R10);
    }
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, fd_slot));
    asm.mov_imm64(Reg::Rsi, 4);
    asm.mov_reg(Reg::Rdx, Reg::R8);
    asm.mov_imm64(Reg::Rax, 72);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, fail_label);
}

fn close_fd(asm: &mut Assembler, fd_slot: i32) {
    let skip = asm.label();
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, fd_slot));
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Less, skip);
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    asm.bind(skip);
}

fn poll_wait(asm: &mut Assembler, events: i32, timeout_slot: i32, fail_label: usize) {
    asm.mov_mem_reg32(Mem::new(Reg::Rbp, POLL_FD), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, POLL_FD + 4), events);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, timeout_slot));
    asm.lea(Reg::Rdi, Mem::new(Reg::Rbp, POLL_FD));
    asm.mov_imm64(Reg::Rsi, 1);
    asm.mov_imm64(Reg::Rax, 7);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, fail_label);
}

fn read_error(asm: &mut Assembler, fail_label: usize) {
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, OPT_VALUE), 0);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, OPT_LEN), 4);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, SAVED_FD));
    asm.mov_imm64(Reg::Rsi, 1);
    asm.mov_imm64(Reg::Rdx, SO_ERROR);
    asm.lea(Reg::R10, Mem::new(Reg::Rbp, OPT_VALUE));
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, OPT_LEN));
    asm.mov_imm64(Reg::Rax, 55);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, fail_label);
    asm.mov32_mem(Reg::Rax, Mem::new(Reg::Rbp, OPT_VALUE));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, fail_label);
}

pub fn tcp_connect(asm: &mut Assembler) {
    let fail_label = asm.label();
    let fail_restore = asm.label();
    let cleanup = asm.label();
    let wait = asm.label();
    let connected = asm.label();
    prologue(asm);
    check_port(asm, Reg::Rdi, fail_label);
    asm.test(Reg::Rsi, Reg::Rsi);
    asm.jump_if(Cond::LessEqual, fail_label);
    asm.alu_imm32(AluOp::Compare, Reg::Rsi, MAX_TIMEOUT_MS);
    asm.jump_if(Cond::Greater, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, SAVED_TIMEOUT), Reg::Rsi);
    build_sockaddr(asm, Reg::Rdi);
    socket_fd(asm, 1, 6, cleanup);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, SAVED_FD), Reg::R8);
    set_nonblocking(asm, SAVED_FD, true, cleanup);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, SAVED_FD));
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::Rdx, 16);
    asm.mov_imm64(Reg::Rax, 42);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, connected);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EINPROGRESS_NEG);
    asm.jump_if(Cond::NotEqual, fail_restore);
    asm.bind(wait);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, SAVED_FD));
    poll_wait(asm, POLLOUT, SAVED_TIMEOUT, fail_restore);
    read_error(asm, fail_restore);
    asm.bind(connected);
    set_nonblocking(asm, SAVED_FD, false, cleanup);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, SAVED_FD));
    epilogue(asm);
    asm.bind(fail_restore);
    set_nonblocking(asm, SAVED_FD, false, cleanup);
    asm.bind(cleanup);
    close_fd(asm, SAVED_FD);
    fail(asm, fail_label);
}

pub fn tcp_accept(asm: &mut Assembler) {
    let fail_label = asm.label();
    let fail_restore = asm.label();
    let cleanup_new = asm.label();
    let loop_label = asm.label();
    let err_check = asm.label();
    let do_poll = asm.label();
    let poll_ready = asm.label();
    let accepted = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, SAVED_FD), Reg::Rdi);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, OPT_LEN), 16);
    asm.mov_imm64(Reg::Rsi, 1);
    asm.mov_imm64(Reg::Rdx, SO_RCVTIMEO);
    asm.lea(Reg::R10, Mem::new(Reg::Rbp, TIME_VAL));
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, OPT_LEN));
    asm.mov_imm64(Reg::Rax, 55);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, fail_label);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, TIME_VAL));
    asm.mov_imm64(Reg::Rcx, 1000);
    asm.imul(Reg::Rax, Reg::Rcx);
    asm.mov_reg(Reg::R8, Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, TIME_VAL + 8));
    asm.zero_reg(Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, 1000);
    asm.div(Reg::Rcx);
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::R8);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, SAVED_TIMEOUT), Reg::Rax);
    set_nonblocking(asm, SAVED_FD, true, fail_label);
    asm.bind(loop_label);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, SAVED_FD));
    asm.zero_reg(Reg::Rsi);
    asm.zero_reg(Reg::Rdx);
    asm.mov_imm64(Reg::Rax, 43);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, accepted);
    asm.bind(err_check);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EAGAIN_NEG);
    asm.jump_if(Cond::Equal, do_poll);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EINTR_NEG);
    asm.jump_if(Cond::Equal, loop_label);
    asm.jump(fail_restore);
    asm.bind(do_poll);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, SAVED_FD));
    asm.mov_mem_reg32(Mem::new(Reg::Rbp, POLL_FD), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, POLL_FD + 4), POLLIN);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, SAVED_TIMEOUT));
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::NotEqual, poll_ready);
    asm.mov_imm64(Reg::Rdx, u64::MAX);
    asm.bind(poll_ready);
    asm.lea(Reg::Rdi, Mem::new(Reg::Rbp, POLL_FD));
    asm.mov_imm64(Reg::Rsi, 1);
    asm.mov_imm64(Reg::Rax, 7);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, fail_restore);
    asm.jump(loop_label);
    asm.bind(accepted);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, SAVED_NEW), Reg::Rax);
    set_nonblocking(asm, SAVED_FD, false, cleanup_new);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, SAVED_NEW));
    set_nodelay(asm);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, SAVED_NEW));
    epilogue(asm);
    asm.bind(fail_restore);
    set_nonblocking(asm, SAVED_FD, false, fail_label);
    asm.jump(fail_label);
    asm.bind(cleanup_new);
    close_fd(asm, SAVED_NEW);
    asm.bind(fail_label);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    epilogue(asm);
}
