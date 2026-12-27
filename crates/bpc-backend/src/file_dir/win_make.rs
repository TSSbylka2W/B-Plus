use crate::imports::Imports;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME: i32 = 96;
const PATH: i32 = -8;
const LENGTH: i32 = -16;
const BUFFER: i32 = -24;
const INDEX: i32 = -32;
const SEPARATOR: i32 = -40;
const SLASH: i32 = 47;
const BACKSLASH: i32 = 92;
const ALREADY_EXISTS: u64 = 183;
const DIRECTORY_FLAG: i32 = 0x10;

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

fn length_scan(asm: &mut Assembler) {
    let scan = asm.label();
    let done = asm.label();
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, PATH));
    asm.mov_imm64(Reg::R9, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R10, Mem::with_index(Reg::R8, Reg::R9, 0));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, done);
    asm.inc(Reg::R9);
    asm.jump(scan);
    asm.bind(done);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, LENGTH), Reg::R9);
}

fn copy_path(asm: &mut Assembler) {
    let copy = asm.label();
    let done = asm.label();
    asm.mov_imm64(Reg::R8, 0);
    asm.bind(copy);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, PATH));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, BUFFER));
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R9, Reg::R8, 0));
    asm.mov_mem_reg8(Mem::with_index(Reg::R10, Reg::R8, 0), Reg::R11);
    asm.inc(Reg::R8);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, LENGTH));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::Rdx);
    asm.jump_if(Cond::BelowEqual, copy);
    asm.bind(done);
}

fn emit_check(asm: &mut Assembler, imports: &Imports, label: usize) {
    let ok = asm.label();
    let fail = asm.label();
    asm.bind(label);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 40);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::R8);
    asm.mov_reg(Reg::Rcx, Reg::R8);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.call_import(imports.create_directory);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, ok);
    asm.call_import(imports.get_last_error);
    asm.mov_imm64(Reg::R11, ALREADY_EXISTS);
    asm.alu_reg32(AluOp::Compare, Reg::Rax, Reg::R11);
    asm.jump_if(Cond::NotEqual, fail);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rsp, 32));
    asm.call_import(imports.get_file_attributes);
    asm.mov_imm64(Reg::R11, u64::from(u32::MAX));
    asm.alu_reg32(AluOp::Compare, Reg::Rax, Reg::R11);
    asm.jump_if(Cond::Equal, fail);
    asm.test_imm32(Reg::Rax, DIRECTORY_FLAG);
    asm.jump_if(Cond::Equal, fail);
    asm.bind(ok);
    asm.mov_imm64(Reg::Rax, 0);
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 40);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 40);
    asm.ret();
}

fn separator_step(
    asm: &mut Assembler,
    check: usize,
    fail: usize,
    advance: usize,
    separator: usize,
) {
    asm.bind(separator);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Equal, advance);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, SEPARATOR), Reg::R11);
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R10, Reg::R8, -1));
    asm.alu_imm32(AluOp::Compare, Reg::R11, SLASH);
    asm.jump_if(Cond::Equal, advance);
    asm.alu_imm32(AluOp::Compare, Reg::R11, BACKSLASH);
    asm.jump_if(Cond::Equal, advance);
    asm.alu_imm32(AluOp::Compare, Reg::R11, i32::from(b':'));
    asm.jump_if(Cond::Equal, advance);
    asm.mov_mem_imm8(Mem::with_index(Reg::R10, Reg::R8, 0), 0);
    asm.mov_reg(Reg::R8, Reg::R10);
    asm.call_label(check);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, fail);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, BUFFER));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, INDEX));
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, SEPARATOR));
    asm.mov_mem_reg8(Mem::with_index(Reg::R10, Reg::R8, 0), Reg::R11);
}

fn path_loop(asm: &mut Assembler, check: usize, fail: usize) {
    let scan = asm.label();
    let separator = asm.label();
    let advance = asm.label();
    let finish = asm.label();
    let success = asm.label();
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, INDEX), Reg::Rax);
    asm.bind(scan);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, INDEX));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, LENGTH));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::Equal, finish);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, BUFFER));
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R10, Reg::R8, 0));
    asm.alu_imm32(AluOp::Compare, Reg::R11, SLASH);
    asm.jump_if(Cond::Equal, separator);
    asm.alu_imm32(AluOp::Compare, Reg::R11, BACKSLASH);
    asm.jump_if(Cond::NotEqual, advance);
    separator_step(asm, check, fail, advance, separator);
    asm.bind(advance);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, INDEX));
    asm.inc(Reg::R8);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, INDEX), Reg::R8);
    asm.jump(scan);
    asm.bind(finish);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, BUFFER));
    asm.call_label(check);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, fail);
    asm.bind(success);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
}

pub fn file_make_dir(asm: &mut Assembler, layout: &Layout, imports: &Imports) {
    let check = asm.label();
    let fail = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, PATH), Reg::Rcx);
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, fail);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::Rcx, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, fail);
    length_scan(asm);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, LENGTH));
    asm.inc(Reg::Rcx);
    asm.call_label(layout.alloc());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, BUFFER), Reg::Rax);
    copy_path(asm);
    path_loop(asm, check, fail);
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    epilogue(asm);
    emit_check(asm, imports, check);
}
