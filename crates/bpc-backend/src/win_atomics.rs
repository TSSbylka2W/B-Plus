use crate::imports::Imports;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FUTEX_FRAME: i32 = 64;
const FUTEX_WAKE_FRAME: i32 = 32;
const FUTEX_WORD_BYTES: u64 = 4;
const MAX_FINITE_TIMEOUT: u64 = 0xFFFF_FFFE;
const INFINITE_TIMEOUT: u64 = 0xFFFF_FFFF;
const ERROR_TIMEOUT: i32 = 1460;

pub fn mutex_rank(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn func_addr(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rcx);
    asm.ret();
}

pub fn atomic_load(asm: &mut Assembler) {
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rcx, 0));
    asm.ret();
}

pub fn atomic_store(asm: &mut Assembler) {
    asm.mov_mem_reg(Mem::new(Reg::Rcx, 0), Reg::Rdx);
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.ret();
}

pub fn atomic_add(asm: &mut Assembler) {
    asm.data(&[0xF0, 0x48, 0x0F, 0xC1, 0x11]);
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.ret();
}

pub fn atomic_cas(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.data(&[0xF0, 0x4C, 0x0F, 0xB1, 0x01]);
    asm.ret();
}

pub fn atomic_fence(asm: &mut Assembler) {
    asm.data(&[0x0F, 0xAE, 0xF0]);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn mutex_lock(asm: &mut Assembler) {
    let retry = asm.label();
    let done = asm.label();
    asm.mov_imm64(Reg::Rax, 0);
    asm.bind(retry);
    asm.mov_imm64(Reg::Rdx, 1);
    asm.data(&[0xF0, 0x48, 0x0F, 0xB1, 0x11]);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, done);
    asm.mov_imm64(Reg::Rax, 0);
    asm.jump(retry);
    asm.bind(done);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn mutex_unlock(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rcx, 0), Reg::Rax);
    asm.ret();
}

pub fn futex_wait(asm: &mut Assembler, imports: &Imports) {
    let invalid = asm.label();
    let infinite = asm.label();
    let timeout_ready = asm.label();
    let mismatch = asm.label();
    let failed = asm.label();
    let timed_out = asm.label();
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FUTEX_FRAME);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdx);
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, invalid);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Less, infinite);
    asm.mov_reg(Reg::R9, Reg::R8);
    asm.mov_imm64(Reg::R10, MAX_FINITE_TIMEOUT);
    asm.alu_reg(AluOp::Compare, Reg::R9, Reg::R10);
    asm.jump_if(Cond::BelowEqual, timeout_ready);
    asm.mov_imm64(Reg::R9, MAX_FINITE_TIMEOUT);
    asm.jump(timeout_ready);
    asm.bind(infinite);
    asm.mov_imm64(Reg::R9, INFINITE_TIMEOUT);
    asm.bind(timeout_ready);
    asm.mov32_mem(Reg::R10, Mem::new(Reg::Rcx, 0));
    asm.alu_reg32(AluOp::Compare, Reg::R10, Reg::Rdx);
    asm.jump_if(Cond::NotEqual, mismatch);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::R8, FUTEX_WORD_BYTES);
    asm.call_import(imports.wait_on_address);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, failed);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
    asm.bind(mismatch);
    asm.mov_imm64(Reg::Rax, 1);
    asm.leave();
    asm.ret();
    asm.bind(failed);
    asm.call_import(imports.get_last_error);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, ERROR_TIMEOUT);
    asm.jump_if(Cond::Equal, timed_out);
    asm.mov_imm64(Reg::Rax, (-2_i64).cast_unsigned());
    asm.leave();
    asm.ret();
    asm.bind(timed_out);
    asm.mov_imm64(Reg::Rax, (-1_i64).cast_unsigned());
    asm.leave();
    asm.ret();
    asm.bind(invalid);
    asm.mov_imm64(Reg::Rax, (-2_i64).cast_unsigned());
    asm.leave();
    asm.ret();
}

pub fn futex_wake(asm: &mut Assembler, imports: &Imports) {
    let invalid = asm.label();
    let wake_all = asm.label();
    let done = asm.label();
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FUTEX_WAKE_FRAME);
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, invalid);
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::LessEqual, wake_all);
    asm.alu_imm32(AluOp::Compare, Reg::Rdx, 1);
    asm.jump_if(Cond::NotEqual, wake_all);
    asm.call_import(imports.wake_by_address_single);
    asm.jump(done);
    asm.bind(wake_all);
    asm.call_import(imports.wake_by_address_all);
    asm.bind(done);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
    asm.bind(invalid);
    asm.mov_imm64(Reg::Rax, (-2_i64).cast_unsigned());
    asm.leave();
    asm.ret();
}
