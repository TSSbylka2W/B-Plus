use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const SYS_MMAP: u64 = 9;
const SYS_MUNMAP: u64 = 11;
const SYS_CLONE: u64 = 56;
const SYS_EXIT: u64 = 60;
const SYS_WAIT4: u64 = 61;
const PROT_READ_WRITE: u64 = 3;
const MAP_PRIVATE_ANONYMOUS: u64 = 0x22;
const MAP_FAILED: u64 = u64::MAX;
const CLONE_FLAGS: u64 = 0x0000_0F11;
const STACK_BYTES: u64 = 0x0010_0000;
const CONTEXT_BYTES: u64 = 0x1000;
const MAP_BYTES: u64 = STACK_BYTES + CONTEXT_BYTES;
const CTX_FUNC: i32 = 0;
const CTX_ARG: i32 = 8;
const CTX_THREAD: i32 = 16;
const CTX_RESULT: i32 = 24;
const EINTR_NEG: i32 = -4;
const FRAME: i32 = 32;

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.push(Reg::R12);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

fn epilogue(asm: &mut Assembler) {
    asm.alu_imm32(AluOp::Add, Reg::Rsp, FRAME);
    asm.pop(Reg::R12);
    asm.leave();
    asm.ret();
}

pub fn spawn(asm: &mut Assembler) {
    let invalid = asm.label();
    let failed = asm.label();
    let child = asm.label();
    let skip_call = asm.label();
    let done = asm.label();
    prologue(asm);
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Equal, invalid);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rsi);
    asm.zero_reg(Reg::Rdi);
    asm.mov_imm64(Reg::Rsi, MAP_BYTES);
    asm.mov_imm64(Reg::Rdx, PROT_READ_WRITE);
    asm.mov_imm64(Reg::R10, MAP_PRIVATE_ANONYMOUS);
    asm.mov_imm64(Reg::R8, MAP_FAILED);
    asm.zero_reg(Reg::R9);
    asm.mov_imm64(Reg::Rax, SYS_MMAP);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, invalid);
    asm.mov_reg(Reg::R12, Reg::Rax);
    fill_context(asm);
    asm.mov_imm64(Reg::Rdi, CLONE_FLAGS);
    asm.mov_reg(Reg::Rsi, Reg::R12);
    asm.mov_imm64(Reg::R11, MAP_BYTES);
    asm.alu_reg(AluOp::Add, Reg::Rsi, Reg::R11);
    asm.zero_reg(Reg::Rdx);
    asm.zero_reg(Reg::R10);
    asm.zero_reg(Reg::R8);
    asm.mov_imm64(Reg::Rax, SYS_CLONE);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, child);
    asm.jump_if(Cond::Less, failed);
    asm.mov_mem_reg(Mem::new(Reg::R12, CTX_THREAD), Reg::Rax);
    asm.mov_reg(Reg::Rax, Reg::R12);
    asm.jump(done);
    asm.bind(failed);
    release_mapping(asm);
    asm.bind(invalid);
    asm.zero_reg(Reg::Rax);
    asm.bind(done);
    epilogue(asm);
    asm.bind(child);
    emit_child(asm, skip_call);
}

fn fill_context(asm: &mut Assembler) {
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -16));
    asm.mov_mem_reg(Mem::new(Reg::R12, CTX_FUNC), Reg::R10);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -24));
    asm.mov_mem_reg(Mem::new(Reg::R12, CTX_ARG), Reg::R10);
    asm.zero_reg(Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::R12, CTX_THREAD), Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::R12, CTX_RESULT), Reg::R10);
}

fn emit_child(asm: &mut Assembler, skip_call: usize) {
    asm.alu_imm32(AluOp::And, Reg::Rsp, -16);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::R12, CTX_FUNC));
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::R12, CTX_ARG));
    asm.zero_reg(Reg::Rax);
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, skip_call);
    asm.call_reg(Reg::R11);
    asm.bind(skip_call);
    asm.mov_mem_reg(Mem::new(Reg::R12, CTX_RESULT), Reg::Rax);
    asm.zero_reg(Reg::Rdi);
    asm.mov_imm64(Reg::Rax, SYS_EXIT);
    asm.syscall();
}

fn release_mapping(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rdi, Reg::R12);
    asm.mov_imm64(Reg::Rsi, MAP_BYTES);
    asm.mov_imm64(Reg::Rax, SYS_MUNMAP);
    asm.syscall();
}

pub fn join(asm: &mut Assembler) {
    let invalid = asm.label();
    let retry = asm.label();
    let done = asm.label();
    prologue(asm);
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Equal, invalid);
    asm.mov_reg(Reg::R12, Reg::Rdi);
    asm.bind(retry);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::R12, CTX_THREAD));
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Equal, invalid);
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, -24));
    asm.zero_reg(Reg::Rdx);
    asm.zero_reg(Reg::R10);
    asm.mov_imm64(Reg::Rax, SYS_WAIT4);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EINTR_NEG);
    asm.jump_if(Cond::Equal, retry);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, invalid);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::R12, CTX_RESULT));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rax);
    release_mapping(asm);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.jump(done);
    asm.bind(invalid);
    asm.zero_reg(Reg::Rax);
    asm.bind(done);
    epilogue(asm);
}
