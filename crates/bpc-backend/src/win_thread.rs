use crate::imports::Imports;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const CONTEXT_BYTES: u64 = 32;
const CONTEXT_FUNC: i32 = 0;
const CONTEXT_ARG: i32 = 8;
const CONTEXT_THREAD: i32 = 16;
const CONTEXT_RESULT: i32 = 24;
const SPAWN_FRAME: i32 = 96;
const JOIN_FRAME: i32 = 64;
const ENTRY_FRAME: i32 = 64;
const INFINITE: u64 = 0xFFFF_FFFF;
const COMMIT_RESERVE: u64 = 0x3000;
const PAGE_READ_WRITE: u64 = 4;

pub fn spawn(asm: &mut Assembler, imports: &Imports) {
    let entry = asm.label();
    let failed = asm.label();
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, SPAWN_FRAME);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, 0);
    asm.mov_imm64(Reg::Rdx, CONTEXT_BYTES);
    asm.mov_imm64(Reg::R8, COMMIT_RESERVE);
    asm.mov_imm64(Reg::R9, PAGE_READ_WRITE);
    asm.call_import(imports.virtual_alloc);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, failed);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg(Mem::new(Reg::Rax, CONTEXT_FUNC), Reg::R10);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -16));
    asm.mov_mem_reg(Mem::new(Reg::Rax, CONTEXT_ARG), Reg::R10);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rax, CONTEXT_THREAD), Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rax, CONTEXT_RESULT), Reg::R10);
    asm.mov_imm64(Reg::Rcx, 0);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.lea_rip(Reg::R8, entry);
    asm.mov_reg(Reg::R9, Reg::Rax);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 40), Reg::R10);
    asm.call_import(imports.create_thread);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, failed);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -24));
    asm.mov_mem_reg(Mem::new(Reg::R10, CONTEXT_THREAD), Reg::Rax);
    asm.mov_reg(Reg::Rax, Reg::R10);
    asm.leave();
    asm.ret();
    asm.bind(failed);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
    asm.bind(entry);
    emit_entry(asm);
}

fn emit_entry(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, ENTRY_FRAME);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_reg(Reg::R10, Reg::Rcx);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::R10, CONTEXT_FUNC));
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::R10, CONTEXT_ARG));
    asm.call_reg(Reg::R11);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg(Mem::new(Reg::R10, CONTEXT_RESULT), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}

pub fn join(asm: &mut Assembler, imports: &Imports) {
    let invalid = asm.label();
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, JOIN_FRAME);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, invalid);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rcx, CONTEXT_THREAD));
    asm.mov_imm64(Reg::Rdx, INFINITE);
    asm.call_import(imports.wait_for_single_object);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::R10, CONTEXT_RESULT));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::R11);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::R10, CONTEXT_THREAD));
    asm.call_import(imports.close_handle);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.leave();
    asm.ret();
    asm.bind(invalid);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}
