use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME: i32 = 256;
const PATH: i32 = -8;
const BUFFER: i32 = -16;
const LENGTH: i32 = -24;
const INDEX: i32 = -32;
const STAT_BASE: i32 = -256;
const STAT_MODE: i32 = STAT_BASE + 24;
const MODE: u64 = 0o755;
const SYS_MKDIR: u64 = 83;
const SYS_NEWFSTATAT: u64 = 262;
const AT_FDCWD: u64 = u64::MAX - 99;
const EEXIST: i32 = -17;
const FILE_TYPE_MASK: i32 = 0o170_000;
const DIRECTORY_TYPE: i32 = 0o040_000;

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
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, PATH));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::Rsi, Reg::Rdx, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, done);
    asm.inc(Reg::Rdx);
    asm.jump(scan);
    asm.bind(done);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, LENGTH), Reg::Rdx);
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

fn check_prefix(asm: &mut Assembler, label: usize) {
    let ok = asm.label();
    let fail = asm.label();
    asm.bind(label);
    asm.mov_imm64(Reg::Rsi, MODE);
    asm.mov_imm64(Reg::Rax, SYS_MKDIR);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, ok);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, EEXIST);
    asm.jump_if(Cond::NotEqual, fail);
    asm.mov_reg(Reg::Rsi, Reg::Rdi);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, STAT_BASE));
    asm.mov_imm64(Reg::Rdi, AT_FDCWD);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_imm64(Reg::Rax, SYS_NEWFSTATAT);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, fail);
    asm.mov32_mem(Reg::R10, Mem::new(Reg::Rbp, STAT_MODE));
    asm.alu_imm32(AluOp::And, Reg::R10, FILE_TYPE_MASK);
    asm.alu_imm32(AluOp::Compare, Reg::R10, DIRECTORY_TYPE);
    asm.jump_if(Cond::NotEqual, fail);
    asm.bind(ok);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

fn prefix_loop(asm: &mut Assembler, check: usize) {
    let scan = asm.label();
    let advance = asm.label();
    let finish = asm.label();
    let failed = asm.label();
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, INDEX), Reg::Rax);
    asm.bind(scan);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, INDEX));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, LENGTH));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::Equal, finish);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, BUFFER));
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R10, Reg::R8, 0));
    asm.alu_imm32(AluOp::Compare, Reg::R11, i32::from(b'/'));
    asm.jump_if(Cond::NotEqual, advance);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Equal, advance);
    asm.mov_mem_imm8(Mem::with_index(Reg::R10, Reg::R8, 0), 0);
    asm.mov_reg(Reg::Rdi, Reg::R10);
    asm.call_label(check);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, BUFFER));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, INDEX));
    asm.mov_mem_imm8(Mem::with_index(Reg::R10, Reg::R8, 0), 47);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, failed);
    asm.bind(advance);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, INDEX));
    asm.inc(Reg::R8);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, INDEX), Reg::R8);
    asm.jump(scan);
    asm.bind(finish);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, BUFFER));
    asm.call_label(check);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, failed);
    asm.mov_imm64(Reg::Rax, 0);
    asm.jump(failed);
    asm.bind(failed);
    epilogue(asm);
}

pub fn file_make_dir(asm: &mut Assembler, layout: &Layout) {
    let check = asm.label();
    let fail = asm.label();
    prologue(asm);
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, PATH), Reg::Rdi);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::Rdi, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, fail);
    length_scan(asm);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, LENGTH));
    asm.inc(Reg::Rdi);
    asm.call_label(layout.alloc());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, BUFFER), Reg::Rax);
    copy_path(asm);
    prefix_loop(asm, check);
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    epilogue(asm);
    check_prefix(asm, check);
}
