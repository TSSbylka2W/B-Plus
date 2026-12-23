use crate::imports::Imports;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME_MMAP: i32 = 160;
const FRAME_CLOSE: i32 = 64;
const FRAME_BSP: i32 = 128;
const GENERIC_READ: u64 = 0x8000_0000;
const FILE_SHARE_READ_WRITE: u64 = 3;
const OPEN_EXISTING: u64 = 3;
const FILE_FLAG_SEQUENTIAL_SCAN: u64 = 0x0800_0000;
const PAGE_READONLY: u64 = 2;
const FILE_MAP_READ: u64 = 4;

fn prologue(asm: &mut Assembler, frame: i32) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, frame);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

fn stack_arg(asm: &mut Assembler, slot: i32, value: u64) {
    asm.mov_imm64(Reg::Rax, value);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, slot), Reg::Rax);
}

pub fn mmap_open(asm: &mut Assembler, imports: &Imports) {
    let fail = asm.label();
    let fail_file = asm.label();
    let fail_mapping = asm.label();
    prologue(asm, FRAME_MMAP);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdx);
    asm.mov_imm64(Reg::Rdx, GENERIC_READ);
    asm.mov_imm64(Reg::R8, FILE_SHARE_READ_WRITE);
    asm.mov_imm64(Reg::R9, 0);
    stack_arg(asm, 32, OPEN_EXISTING);
    stack_arg(asm, 40, FILE_FLAG_SEQUENTIAL_SCAN);
    stack_arg(asm, 48, 0);
    asm.call_import(imports.create_file);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, -1);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, -32));
    asm.call_import(imports.get_file_size);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_file);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -32));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::LessEqual, fail_file);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -24));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::R8, PAGE_READONLY);
    asm.mov_imm64(Reg::R9, 0);
    stack_arg(asm, 32, 0);
    stack_arg(asm, 40, 0);
    asm.call_import(imports.create_mapping);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_file);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.mov_imm64(Reg::Rdx, FILE_MAP_READ);
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
    stack_arg(asm, 32, 0);
    asm.call_import(imports.map_view);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_mapping);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -48), Reg::Rax);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -40));
    asm.call_import(imports.close_handle);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -24));
    asm.call_import(imports.close_handle);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -32));
    asm.mov_mem_reg(Mem::new(Reg::R10, 0), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -48));
    epilogue(asm);
    asm.bind(fail_mapping);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -40));
    asm.call_import(imports.close_handle);
    asm.bind(fail_file);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -24));
    asm.call_import(imports.close_handle);
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
}

pub fn mmap_close(asm: &mut Assembler, imports: &Imports) {
    let done = asm.label();
    prologue(asm, FRAME_CLOSE);
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, done);
    asm.call_import(imports.unmap_view);
    asm.bind(done);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
}

fn load_local(asm: &mut Assembler, register: Reg, offset: i32) {
    asm.mov_reg_mem(register, Mem::new(Reg::Rbp, offset));
}

fn increment(asm: &mut Assembler, offset: i32) {
    load_local(asm, Reg::Rax, offset);
    asm.inc(Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, offset), Reg::Rax);
}

pub fn bsp_run(asm: &mut Assembler) {
    let outer = asm.label();
    let inner = asm.label();
    let next_tick = asm.label();
    let done = asm.label();
    prologue(asm, FRAME_BSP);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::R8);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::R9);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -48), 0);
    asm.bind(outer);
    load_local(asm, Reg::Rax, -48);
    load_local(asm, Reg::R10, -16);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R10);
    asm.jump_if(Cond::GreaterEqual, done);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -40), 0);
    asm.bind(inner);
    load_local(asm, Reg::Rax, -40);
    load_local(asm, Reg::R10, -8);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R10);
    asm.jump_if(Cond::GreaterEqual, next_tick);
    load_local(asm, Reg::Rcx, -40);
    load_local(asm, Reg::Rdx, -24);
    load_local(asm, Reg::R10, -32);
    asm.call_reg(Reg::R10);
    increment(asm, -40);
    asm.jump(inner);
    asm.bind(next_tick);
    increment(asm, -48);
    asm.jump(outer);
    asm.bind(done);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
}
