use crate::imports::Imports;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME: i32 = 96;
const GENERIC_READ: u64 = 0x8000_0000;
const GENERIC_WRITE: u64 = 0x4000_0000;
const FILE_APPEND_DATA: u64 = 0x4;
const OPEN_EXISTING: u64 = 3;
const CREATE_ALWAYS: u64 = 2;
const OPEN_ALWAYS: u64 = 4;

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

fn fail(asm: &mut Assembler, label: usize) {
    asm.bind(label);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    epilogue(asm);
}

fn call_create(asm: &mut Assembler, imports: &Imports, access: u64, disposition: u64) {
    asm.mov_imm64(Reg::Rdx, access);
    asm.mov_imm64(Reg::R8, 3);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_imm64(Reg::Rax, disposition);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0x80);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 40), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 48), Reg::Rax);
    asm.call_import(imports.create_file);
}

fn check_handle(asm: &mut Assembler, fail_label: usize) {
    asm.alu_imm32(AluOp::Compare, Reg::Rax, -1);
    asm.jump_if(Cond::Equal, fail_label);
}

pub fn file_open(asm: &mut Assembler, imports: &Imports) {
    let read_arm = asm.label();
    let write_arm = asm.label();
    let append_arm = asm.label();
    let done = asm.label();
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::Equal, read_arm);
    asm.alu_imm32(AluOp::Compare, Reg::Rdx, 1);
    asm.jump_if(Cond::Equal, write_arm);
    asm.alu_imm32(AluOp::Compare, Reg::Rdx, 2);
    asm.jump_if(Cond::Equal, append_arm);
    asm.jump(fail_label);
    asm.bind(read_arm);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    call_create(asm, imports, GENERIC_READ, OPEN_EXISTING);
    asm.jump(done);
    asm.bind(write_arm);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    call_create(asm, imports, GENERIC_WRITE, CREATE_ALWAYS);
    asm.jump(done);
    asm.bind(append_arm);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    call_create(asm, imports, FILE_APPEND_DATA, OPEN_ALWAYS);
    asm.bind(done);
    check_handle(asm, fail_label);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn file_read(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rax);
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.read_file);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -8));
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn file_write(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rax);
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.write_file);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -8));
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn file_close(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    asm.call_import(imports.close_handle);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn file_remove(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    asm.call_import(imports.delete_file);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn file_size(asm: &mut Assembler, imports: &Imports) {
    let close_fail = asm.label();
    let fail_label = asm.label();
    prologue(asm);
    call_create(asm, imports, GENERIC_READ, OPEN_EXISTING);
    check_handle(asm, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.call_import(imports.get_file_size);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, close_fail);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.call_import(imports.close_handle);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -16));
    epilogue(asm);
    asm.bind(close_fail);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.call_import(imports.close_handle);
    fail(asm, fail_label);
}

pub fn file_exists(asm: &mut Assembler, imports: &Imports) {
    let missing = asm.label();
    prologue(asm);
    call_create(asm, imports, GENERIC_READ, OPEN_EXISTING);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, -1);
    asm.jump_if(Cond::Equal, missing);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.call_import(imports.close_handle);
    asm.mov_imm64(Reg::Rax, 1);
    epilogue(asm);
    asm.bind(missing);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
}

pub fn read_file(asm: &mut Assembler, imports: &Imports, layout: &mut Layout) {
    let empty = layout.string_label(asm, b"");
    let opened = asm.label();
    let allocated = asm.label();
    let loop_label = asm.label();
    let done = asm.label();
    let close_fail = asm.label();
    let fail_label = asm.label();
    prologue(asm);
    call_create(asm, imports, GENERIC_READ, OPEN_EXISTING);
    check_handle(asm, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.call_import(imports.get_file_size);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, opened);
    asm.jump(close_fail);
    asm.bind(opened);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -16));
    asm.inc(Reg::Rcx);
    asm.call_label(layout.alloc());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, allocated);
    asm.jump(close_fail);
    asm.bind(allocated);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::Rax);
    asm.bind(loop_label);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -32));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R10);
    asm.jump_if(Cond::BelowEqual, done);
    asm.alu_reg(AluOp::Subtract, Reg::R8, Reg::R10);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, -24));
    asm.alu_reg(AluOp::Add, Reg::Rdx, Reg::R10);
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -40));
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.read_file);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, done);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -40));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, done);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -32));
    asm.alu_reg(AluOp::Add, Reg::R10, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::R10);
    asm.jump(loop_label);
    asm.bind(done);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -24));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, -32));
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::R9);
    asm.mov_mem_imm8(Mem::new(Reg::R8, 0), 0);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.call_import(imports.close_handle);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -24));
    epilogue(asm);
    asm.bind(close_fail);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.call_import(imports.close_handle);
    asm.bind(fail_label);
    asm.mov_imm_label(Reg::Rax, empty);
    epilogue(asm);
}

pub fn write_file(asm: &mut Assembler, imports: &Imports, append: bool) {
    let (access, disposition) = if append {
        (FILE_APPEND_DATA, OPEN_ALWAYS)
    } else {
        (GENERIC_WRITE, CREATE_ALWAYS)
    };
    let scan = asm.label();
    let found = asm.label();
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdx);
    call_create(asm, imports, access, disposition);
    check_handle(asm, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rax);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::R9, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R10, Mem::new(Reg::R8, 0));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, found);
    asm.inc(Reg::R8);
    asm.inc(Reg::R9);
    asm.jump(scan);
    asm.bind(found);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::R9);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -24));
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -32));
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.write_file);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::Rax);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -16));
    asm.call_import(imports.close_handle);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -40));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -32));
    epilogue(asm);
    fail(asm, fail_label);
}
