use crate::imports::Imports;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const CALL_FRAME: i32 = 96;
const MAX_ARGUMENTS: i64 = 6;
const STACK_SHADOW: i32 = 32;
const STACK_ARG_STRIDE: i32 = 8;

pub fn dll_open(asm: &mut Assembler, imports: &Imports) {
    forward(asm, imports.load_library);
}

pub fn dll_sym(asm: &mut Assembler, imports: &Imports) {
    forward(asm, imports.get_proc_address);
}

fn forward(asm: &mut Assembler, import: usize) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
    asm.call_import(import);
    asm.leave();
    asm.ret();
}

pub fn c_call(asm: &mut Assembler) {
    let invalid = asm.label();
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, CALL_FRAME);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::R8);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Less, invalid);
    asm.alu_imm32(
        AluOp::Compare,
        Reg::R8,
        i32::try_from(MAX_ARGUMENTS).unwrap_or(6),
    );
    asm.jump_if(Cond::Greater, invalid);
    zero_registers(asm);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, -24));
    load_register_arg(asm, 0, Reg::Rcx);
    load_register_arg(asm, 1, Reg::Rdx);
    load_register_arg(asm, 2, Reg::R8);
    load_register_arg(asm, 3, Reg::R9);
    zero_stack_args(asm);
    load_stack_arg(asm, 4, STACK_SHADOW);
    load_stack_arg(asm, 5, STACK_SHADOW + STACK_ARG_STRIDE);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, -8));
    asm.call_reg(Reg::R11);
    asm.leave();
    asm.ret();
    asm.bind(invalid);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}

fn zero_registers(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rcx, 0);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
}

fn zero_stack_args(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, STACK_SHADOW), Reg::Rax);
    asm.mov_mem_reg(
        Mem::new(Reg::Rsp, STACK_SHADOW + STACK_ARG_STRIDE),
        Reg::Rax,
    );
}

fn load_register_arg(asm: &mut Assembler, index: usize, register: Reg) {
    let skip = asm.label();
    let index_i32 = i32::try_from(index).unwrap_or(0);
    let offset = index_i32.saturating_mul(STACK_ARG_STRIDE);
    asm.alu_imm32(AluOp::Compare, Reg::R11, index_i32);
    asm.jump_if(Cond::LessEqual, skip);
    asm.mov_reg_mem(register, Mem::new(Reg::R10, offset));
    asm.bind(skip);
}

fn load_stack_arg(asm: &mut Assembler, index: usize, slot: i32) {
    let skip = asm.label();
    let index_i32 = i32::try_from(index).unwrap_or(0);
    let offset = index_i32.saturating_mul(STACK_ARG_STRIDE);
    asm.alu_imm32(AluOp::Compare, Reg::R11, index_i32);
    asm.jump_if(Cond::LessEqual, skip);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::R10, offset));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, slot), Reg::Rax);
    asm.bind(skip);
}
