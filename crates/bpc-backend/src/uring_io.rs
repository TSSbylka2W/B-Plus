use crate::uring_runtime::{
    CTX_CQ_RING, CTX_FD, CTX_SQ_RING, CTX_SQES, ERROR_RESULT, PARAM_CQ_HEAD, PARAM_CQ_TAIL,
    PARAM_SQ_ARRAY, PARAM_SQ_MASK, PARAM_SQ_TAIL,
};
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift};

const IORING_OP_SEND: u8 = 26;
const IORING_OP_RECV: u8 = 27;
const SYS_IO_URING_ENTER: u64 = 426;
const IORING_ENTER_GETEVENTS_EXT_ARG: u64 = 9;
const GETEVENTS_BYTES: u64 = 24;
const EINTR_NEG: i32 = -4;
const ETIME_NEG: i32 = -62;
const SUBMIT_FRAME: i32 = 64;
const WAIT_FRAME: i32 = 80;
const ARG_CTX: i32 = -8;
const ARG_FD: i32 = -16;
const ARG_BUF: i32 = -24;
const ARG_LEN: i32 = -32;
const SUBMIT_SLOT: i32 = -40;
const WAIT_CTX: i32 = -8;
const WAIT_TIMEOUT: i32 = -16;
const WAIT_TS_SEC: i32 = -32;
const WAIT_TS_NSEC: i32 = -24;
const WAIT_GE: i32 = -56;
const WAIT_GE_SIGMASK: i32 = -56;
const WAIT_GE_SIGMASKSZ: i32 = -48;
const WAIT_GE_TS: i32 = -40;

fn frame_prologue(asm: &mut Assembler, frame: i32) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, frame);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

fn validate_submit(asm: &mut Assembler, fail: usize) {
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::LessEqual, fail);
    asm.test(Reg::Rsi, Reg::Rsi);
    asm.jump_if(Cond::Less, fail);
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Less, fail);
    asm.mov_imm64(Reg::R11, u64::from(u32::MAX));
    asm.alu_reg(AluOp::Compare, Reg::Rcx, Reg::R11);
    asm.jump_if(Cond::Above, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, ARG_CTX), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, ARG_FD), Reg::Rsi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, ARG_BUF), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, ARG_LEN), Reg::Rcx);
}

fn zero_sqe(asm: &mut Assembler, sqe: Reg) {
    asm.zero_reg(Reg::Rax);
    for offset in [0, 8, 16, 24, 32, 40, 48, 56] {
        asm.mov_mem_reg(Mem::new(sqe, offset), Reg::Rax);
    }
}

fn fill_sqe(asm: &mut Assembler, sqe: Reg, opcode: u8) {
    zero_sqe(asm, sqe);
    asm.mov_imm64(Reg::Rax, u64::from(opcode));
    asm.mov_mem_reg8(Mem::new(sqe, 0), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, ARG_FD));
    asm.mov_mem_reg32(Mem::new(sqe, 4), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, ARG_BUF));
    asm.mov_mem_reg(Mem::new(sqe, 16), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, ARG_LEN));
    asm.mov_mem_reg32(Mem::new(sqe, 24), Reg::Rax);
}

fn prepare_sqe(asm: &mut Assembler, opcode: u8) {
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, ARG_CTX));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::R10, CTX_SQ_RING));
    asm.mov32_mem(Reg::R9, Mem::new(Reg::R10, PARAM_SQ_TAIL));
    asm.mov32_mem(Reg::Rax, Mem::with_index(Reg::R8, Reg::R9, 0));
    asm.mov32_mem(Reg::R11, Mem::new(Reg::R10, PARAM_SQ_MASK));
    asm.mov32_mem(Reg::Rcx, Mem::with_index(Reg::R8, Reg::R11, 0));
    asm.alu_reg(AluOp::And, Reg::Rax, Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, SUBMIT_SLOT), Reg::Rax);
    asm.mov_imm64(Reg::Rcx, 64);
    asm.imul(Reg::Rax, Reg::Rcx);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::R10, CTX_SQES));
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rdx);
    asm.mov_reg(Reg::R11, Reg::Rax);
    fill_sqe(asm, Reg::R11, opcode);
}

fn update_sq_ring(asm: &mut Assembler) {
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, ARG_CTX));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::R10, CTX_SQ_RING));
    asm.mov32_mem(Reg::R9, Mem::new(Reg::R10, PARAM_SQ_ARRAY));
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::R9);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, SUBMIT_SLOT));
    asm.shift_imm8(Shift::Left, Reg::Rcx, 2);
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::Rcx);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, SUBMIT_SLOT));
    asm.mov_mem_reg32(Mem::new(Reg::R8, 0), Reg::Rdx);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::R10, CTX_SQ_RING));
    asm.mov32_mem(Reg::R9, Mem::new(Reg::R10, PARAM_SQ_TAIL));
    asm.mov32_mem(Reg::Rax, Mem::with_index(Reg::R8, Reg::R9, 0));
    asm.inc(Reg::Rax);
    asm.mov_mem_reg32(Mem::with_index(Reg::R8, Reg::R9, 0), Reg::Rax);
}

fn submit_enter(asm: &mut Assembler, fail: usize) {
    let retry = asm.label();
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, ARG_CTX));
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::R10, CTX_FD));
    asm.mov_imm64(Reg::Rsi, 1);
    asm.zero_reg(Reg::Rdx);
    asm.zero_reg(Reg::R10);
    asm.zero_reg(Reg::R8);
    asm.zero_reg(Reg::R9);
    asm.bind(retry);
    asm.mov_imm64(Reg::Rax, SYS_IO_URING_ENTER);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EINTR_NEG);
    asm.jump_if(Cond::Equal, retry);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, fail);
}

fn emit_submit(asm: &mut Assembler, opcode: u8) {
    let fail = asm.label();
    let done = asm.label();
    frame_prologue(asm, SUBMIT_FRAME);
    validate_submit(asm, fail);
    prepare_sqe(asm, opcode);
    update_sq_ring(asm);
    submit_enter(asm, fail);
    asm.mov_imm64(Reg::Rax, 0);
    asm.jump(done);
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, ERROR_RESULT);
    asm.bind(done);
    epilogue(asm);
}

pub fn recv(asm: &mut Assembler) {
    emit_submit(asm, IORING_OP_RECV);
}

pub fn send(asm: &mut Assembler) {
    emit_submit(asm, IORING_OP_SEND);
}

fn check_cq(asm: &mut Assembler, found: usize, empty: usize) {
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, WAIT_CTX));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::R10, CTX_CQ_RING));
    asm.mov32_mem(Reg::R9, Mem::new(Reg::R10, PARAM_CQ_HEAD));
    asm.mov32_mem(Reg::Rax, Mem::with_index(Reg::R8, Reg::R9, 0));
    asm.mov32_mem(Reg::R9, Mem::new(Reg::R10, PARAM_CQ_TAIL));
    asm.mov32_mem(Reg::Rcx, Mem::with_index(Reg::R8, Reg::R9, 0));
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rcx);
    asm.jump_if(Cond::Equal, empty);
    asm.mov32_mem(Reg::Rdx, Mem::new(Reg::R10, PARAM_CQ_HEAD));
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::Rdx);
    asm.mov_mem_reg32(Mem::new(Reg::R8, 0), Reg::Rcx);
    asm.jump(found);
}

fn prepare_getevents(asm: &mut Assembler, zero: usize) {
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, WAIT_TIMEOUT));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, zero);
    asm.zero_reg(Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, WAIT_GE_SIGMASK), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, WAIT_GE_SIGMASKSZ), Reg::Rcx);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, WAIT_TS_SEC));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, WAIT_GE_TS), Reg::Rdx);
    asm.zero_reg(Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, 1000);
    asm.div(Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, WAIT_TS_SEC), Reg::Rax);
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, 1_000_000);
    asm.imul(Reg::Rax, Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, WAIT_TS_NSEC), Reg::Rax);
}

fn wait_for_completion(asm: &mut Assembler, zero: usize, fail: usize) {
    let retry = asm.label();
    asm.bind(retry);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, WAIT_CTX));
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::R10, CTX_FD));
    asm.zero_reg(Reg::Rsi);
    asm.mov_imm64(Reg::Rdx, 1);
    asm.mov_imm64(Reg::R10, IORING_ENTER_GETEVENTS_EXT_ARG);
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, WAIT_GE));
    asm.mov_imm64(Reg::R9, GETEVENTS_BYTES);
    asm.mov_imm64(Reg::Rax, SYS_IO_URING_ENTER);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EINTR_NEG);
    asm.jump_if(Cond::Equal, retry);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, ETIME_NEG);
    asm.jump_if(Cond::Equal, zero);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, fail);
}

pub fn wait(asm: &mut Assembler) {
    let pre_empty = asm.label();
    let found = asm.label();
    let zero = asm.label();
    let fail = asm.label();
    let done = asm.label();
    frame_prologue(asm, WAIT_FRAME);
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::LessEqual, fail);
    asm.test(Reg::Rsi, Reg::Rsi);
    asm.jump_if(Cond::Less, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, WAIT_CTX), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, WAIT_TIMEOUT), Reg::Rsi);
    check_cq(asm, found, pre_empty);
    asm.bind(pre_empty);
    prepare_getevents(asm, zero);
    wait_for_completion(asm, zero, fail);
    check_cq(asm, found, zero);
    asm.bind(found);
    asm.mov_imm64(Reg::Rax, 1);
    asm.jump(done);
    asm.bind(zero);
    asm.zero_reg(Reg::Rax);
    asm.jump(done);
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, ERROR_RESULT);
    asm.bind(done);
    epilogue(asm);
}
