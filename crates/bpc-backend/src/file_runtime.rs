use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME: i32 = 64;
const OPEN_READ: u64 = 0;
const OPEN_WRITE: u64 = 577;
const OPEN_APPEND: u64 = 1089;
const OPEN_MODE: u64 = 420;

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

fn normalize(asm: &mut Assembler) {
    let ok = asm.label();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, ok);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.bind(ok);
}

fn emit_open(asm: &mut Assembler, flags: u64) {
    asm.mov_imm64(Reg::Rdi, u64::MAX - 99);
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::Rdx, flags);
    asm.mov_imm64(Reg::R10, OPEN_MODE);
    asm.mov_imm64(Reg::Rax, 257);
    asm.syscall();
}

pub fn file_open(asm: &mut Assembler) {
    let read = asm.label();
    let write = asm.label();
    let append = asm.label();
    let opened = asm.label();
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    asm.test(Reg::Rsi, Reg::Rsi);
    asm.jump_if(Cond::Equal, read);
    asm.alu_imm32(AluOp::Compare, Reg::Rsi, 1);
    asm.jump_if(Cond::Equal, write);
    asm.alu_imm32(AluOp::Compare, Reg::Rsi, 2);
    asm.jump_if(Cond::Equal, append);
    asm.jump(fail_label);
    asm.bind(read);
    emit_open(asm, OPEN_READ);
    asm.jump(opened);
    asm.bind(write);
    emit_open(asm, OPEN_WRITE);
    asm.jump(opened);
    asm.bind(append);
    emit_open(asm, OPEN_APPEND);
    asm.bind(opened);
    normalize(asm);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn file_read(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 0);
    asm.syscall();
    normalize(asm);
    asm.ret();
}

pub fn file_write(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 1);
    asm.syscall();
    normalize(asm);
    asm.ret();
}

pub fn file_close(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    normalize(asm);
    asm.ret();
}

pub fn file_remove(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 87);
    asm.syscall();
    normalize(asm);
    asm.ret();
}

pub fn file_size(asm: &mut Assembler) {
    let opened = asm.label();
    let done = asm.label();
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    emit_open(asm, OPEN_READ);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, opened);
    asm.jump(fail_label);
    asm.bind(opened);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rax);
    asm.mov_reg(Reg::Rdi, Reg::Rax);
    asm.mov_imm64(Reg::Rsi, 0);
    asm.mov_imm64(Reg::Rdx, 2);
    asm.mov_imm64(Reg::Rax, 8);
    asm.syscall();
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -24));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, done);
    asm.jump(fail_label);
    asm.bind(done);
    normalize(asm);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn file_exists(asm: &mut Assembler) {
    let opened = asm.label();
    let missing = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    emit_open(asm, OPEN_READ);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, opened);
    asm.jump(missing);
    asm.bind(opened);
    asm.mov_reg(Reg::Rdi, Reg::Rax);
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    asm.mov_imm64(Reg::Rax, 1);
    epilogue(asm);
    asm.bind(missing);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
}

pub fn read_file(asm: &mut Assembler, layout: &mut Layout) {
    let empty = layout.string_label(asm, b"");
    let opened = asm.label();
    let sized = asm.label();
    let rewound = asm.label();
    let allocated = asm.label();
    let loop_label = asm.label();
    let done = asm.label();
    let close_fail = asm.label();
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    emit_open(asm, OPEN_READ);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, opened);
    asm.jump(fail_label);
    asm.bind(opened);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rax);
    asm.mov_reg(Reg::Rdi, Reg::Rax);
    asm.mov_imm64(Reg::Rsi, 0);
    asm.mov_imm64(Reg::Rdx, 2);
    asm.mov_imm64(Reg::Rax, 8);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, sized);
    asm.jump(close_fail);
    asm.bind(sized);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::Rsi, 0);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::Rax, 8);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, rewound);
    asm.jump(close_fail);
    asm.bind(rewound);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -24));
    asm.inc(Reg::Rdi);
    asm.call_label(layout.alloc());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, allocated);
    asm.jump(close_fail);
    asm.bind(allocated);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -40), 0);
    asm.bind(loop_label);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -24));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, -40));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::BelowEqual, done);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, -32));
    asm.alu_reg(AluOp::Add, Reg::Rsi, Reg::R9);
    asm.mov_reg(Reg::Rdx, Reg::R8);
    asm.alu_reg(AluOp::Subtract, Reg::Rdx, Reg::R9);
    asm.mov_imm64(Reg::Rax, 0);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, done);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, -40));
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::R9);
    asm.jump(loop_label);
    asm.bind(done);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -32));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, -40));
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::R9);
    asm.mov_mem_imm8(Mem::new(Reg::R8, 0), 0);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -32));
    epilogue(asm);
    asm.bind(close_fail);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    asm.bind(fail_label);
    asm.mov_imm_label(Reg::Rax, empty);
    epilogue(asm);
}

fn text_length(asm: &mut Assembler) {
    let scan = asm.label();
    let found = asm.label();
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::R8, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::Rax, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, found);
    asm.inc(Reg::Rax);
    asm.inc(Reg::R8);
    asm.jump(scan);
    asm.bind(found);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::R8);
}

pub fn write_file(asm: &mut Assembler, append: bool) {
    let flags = if append { OPEN_APPEND } else { OPEN_WRITE };
    let opened = asm.label();
    let loop_label = asm.label();
    let done = asm.label();
    let failed = asm.label();
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rsi);
    text_length(asm);
    emit_open(asm, flags);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, opened);
    asm.jump(fail_label);
    asm.bind(opened);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -40), 0);
    asm.bind(loop_label);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -24));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, -40));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::BelowEqual, done);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -32));
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, -16));
    asm.alu_reg(AluOp::Add, Reg::Rsi, Reg::R9);
    asm.mov_reg(Reg::Rdx, Reg::R8);
    asm.alu_reg(AluOp::Subtract, Reg::Rdx, Reg::R9);
    asm.mov_imm64(Reg::Rax, 1);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, failed);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, -40));
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::R9);
    asm.jump(loop_label);
    asm.bind(done);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -32));
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -40));
    epilogue(asm);
    asm.bind(failed);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -32));
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    asm.bind(fail_label);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    epilogue(asm);
}
