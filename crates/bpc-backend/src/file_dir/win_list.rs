use super::sort::{self, COUNT, TABLE, TOTAL_BYTES};
use crate::imports::Imports;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift};

const FRAME: i32 = 512;
const FIND_DATA: i32 = -480;
const ATTR_OFFSET: i32 = 0;
const NAME_OFFSET: i32 = 44;
const PATH: i32 = -80;
const PATTERN: i32 = -88;
const HANDLE: i32 = -96;
const ENTRY_INDEX: i32 = -104;
const NAMES_CURSOR: i32 = -112;
const LENGTH: i32 = -120;
const DIR_FLAG: i32 = 0x10;
const REPARSE_FLAG: i32 = 0x400;
const SKIP_FLAGS: i32 = DIR_FLAG | REPARSE_FLAG;
const SLASH: i32 = 47;
const BACKSLASH: i32 = 92;

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

fn build_pattern(asm: &mut Assembler, alloc: usize, fail: usize) {
    let scan = asm.label();
    let done = asm.label();
    let copy = asm.label();
    let have_separator = asm.label();
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, PATH));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R8, Reg::Rdx, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, done);
    asm.inc(Reg::Rdx);
    asm.jump(scan);
    asm.bind(done);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, LENGTH), Reg::Rdx);
    asm.mov_reg(Reg::Rcx, Reg::Rdx);
    asm.alu_imm32(AluOp::Add, Reg::Rcx, 3);
    asm.call_label(alloc);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, PATTERN), Reg::Rax);
    asm.mov_imm64(Reg::R8, 0);
    asm.bind(copy);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, PATH));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, PATTERN));
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R9, Reg::R8, 0));
    asm.mov_mem_reg8(Mem::with_index(Reg::R10, Reg::R8, 0), Reg::R11);
    asm.inc(Reg::R8);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, LENGTH));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::Rdx);
    asm.jump_if(Cond::Below, copy);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, PATTERN));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, LENGTH));
    asm.mov_reg(Reg::R8, Reg::R10);
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::R9);
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R10, Reg::R9, -1));
    asm.alu_imm32(AluOp::Compare, Reg::R11, SLASH);
    asm.jump_if(Cond::Equal, have_separator);
    asm.alu_imm32(AluOp::Compare, Reg::R11, BACKSLASH);
    asm.jump_if(Cond::Equal, have_separator);
    asm.mov_mem_imm8(Mem::new(Reg::R8, 0), 92);
    asm.inc(Reg::R8);
    asm.bind(have_separator);
    asm.mov_mem_imm8(Mem::new(Reg::R8, 0), 42);
    asm.inc(Reg::R8);
    asm.mov_mem_imm8(Mem::new(Reg::R8, 0), 0);
}

fn count_current(asm: &mut Assembler) {
    let skip = asm.label();
    let scan = asm.label();
    let found = asm.label();
    asm.mov32_mem(Reg::R11, Mem::new(Reg::Rbp, FIND_DATA + ATTR_OFFSET));
    asm.test_imm32(Reg::R11, SKIP_FLAGS);
    asm.jump_if(Cond::NotEqual, skip);
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, FIND_DATA + NAME_OFFSET));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R8, Reg::Rdx, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, found);
    asm.inc(Reg::Rdx);
    asm.jump(scan);
    asm.bind(found);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, TOTAL_BYTES));
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, TOTAL_BYTES), Reg::R9);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, COUNT));
    asm.inc(Reg::R9);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, COUNT), Reg::R9);
    asm.bind(skip);
}

fn count_loop(asm: &mut Assembler, imports: &Imports) {
    let next = asm.label();
    let done = asm.label();
    count_current(asm);
    asm.bind(next);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, HANDLE));
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, FIND_DATA));
    asm.call_import(imports.find_next_file);
    asm.test32(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, done);
    count_current(asm);
    asm.jump(next);
    asm.bind(done);
}

fn fill_current(asm: &mut Assembler) {
    let skip = asm.label();
    let scan = asm.label();
    let found = asm.label();
    let copy = asm.label();
    let copied = asm.label();
    asm.mov32_mem(Reg::R11, Mem::new(Reg::Rbp, FIND_DATA + ATTR_OFFSET));
    asm.test_imm32(Reg::R11, SKIP_FLAGS);
    asm.jump_if(Cond::NotEqual, skip);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, ENTRY_INDEX));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, COUNT));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::AboveEqual, skip);
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, FIND_DATA + NAME_OFFSET));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R8, Reg::Rdx, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, found);
    asm.inc(Reg::Rdx);
    asm.jump(scan);
    asm.bind(found);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, NAMES_CURSOR));
    asm.mov_imm64(Reg::R10, 0);
    asm.bind(copy);
    asm.alu_reg(AluOp::Compare, Reg::R10, Reg::Rdx);
    asm.jump_if(Cond::AboveEqual, copied);
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R8, Reg::R10, 0));
    asm.mov_mem_reg8(Mem::with_index(Reg::R9, Reg::R10, 0), Reg::R11);
    asm.inc(Reg::R10);
    asm.jump(copy);
    asm.bind(copied);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, ENTRY_INDEX));
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, TABLE));
    asm.mov_reg(Reg::Rax, Reg::R10);
    asm.shift_imm8(Shift::Left, Reg::Rax, 4);
    asm.alu_reg(AluOp::Add, Reg::R11, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::R11, 0), Reg::R9);
    asm.mov_mem_reg(Mem::new(Reg::R11, 8), Reg::Rdx);
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, NAMES_CURSOR), Reg::R9);
    asm.inc(Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, ENTRY_INDEX), Reg::R10);
    asm.bind(skip);
}

fn fill_loop(asm: &mut Assembler, imports: &Imports) {
    let next = asm.label();
    let done = asm.label();
    fill_current(asm);
    asm.bind(next);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, HANDLE));
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, FIND_DATA));
    asm.call_import(imports.find_next_file);
    asm.test32(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, done);
    fill_current(asm);
    asm.jump(next);
    asm.bind(done);
}

fn find_first(asm: &mut Assembler, imports: &Imports, fail: usize) {
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, PATTERN));
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, FIND_DATA));
    asm.call_import(imports.find_first_file);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, -1);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, HANDLE), Reg::Rax);
}

fn close_handle(asm: &mut Assembler, imports: &Imports) {
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, HANDLE));
    asm.call_import(imports.find_close);
}

pub fn file_list(asm: &mut Assembler, layout: &mut Layout, imports: &Imports) {
    let empty = layout.string_label(asm, b"");
    let alloc = layout.alloc();
    let close_empty = asm.label();
    let empty_return = asm.label();
    let counted = asm.label();
    let compare = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, PATH), Reg::Rcx);
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, empty_return);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::Rcx, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, empty_return);
    build_pattern(asm, alloc, empty_return);
    find_first(asm, imports, empty_return);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, COUNT), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, TOTAL_BYTES), Reg::Rax);
    count_loop(asm, imports);
    asm.bind(counted);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, COUNT));
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Equal, close_empty);
    asm.mov_reg(Reg::Rcx, Reg::R8);
    asm.shift_imm8(Shift::Left, Reg::Rcx, 4);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, TOTAL_BYTES));
    asm.alu_reg(AluOp::Add, Reg::Rcx, Reg::R9);
    asm.call_label(alloc);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, close_empty);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, TABLE), Reg::Rax);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, COUNT));
    asm.shift_imm8(Shift::Left, Reg::Rdx, 4);
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, NAMES_CURSOR), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, ENTRY_INDEX), Reg::Rax);
    close_handle(asm, imports);
    find_first(asm, imports, empty_return);
    fill_loop(asm, imports);
    close_handle(asm, imports);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, ENTRY_INDEX));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, COUNT));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::NotEqual, empty_return);
    sort::emit_shell_sort(asm, compare);
    sort::emit_join(asm, Reg::Rcx, alloc, empty_return);
    epilogue(asm);
    asm.bind(close_empty);
    close_handle(asm, imports);
    asm.bind(empty_return);
    asm.mov_imm_label(Reg::Rax, empty);
    epilogue(asm);
    sort::emit_compare(asm, compare);
}
