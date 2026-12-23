use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME_MMAP: i32 = 320;
const FRAME_BSP: i32 = 64;
const SYS_CLOSE: u64 = 3;
const SYS_FSTAT: u64 = 5;
const SYS_MMAP: u64 = 9;
const SYS_MUNMAP: u64 = 11;
const SYS_OPENAT: u64 = 257;
const AT_FDCWD: u64 = u64::MAX - 99;
const FILE_MODE_READ: u64 = 0;
const PROT_READ: u64 = 1;
const MAP_PRIVATE: u64 = 2;
const STAT_SIZE_OFFSET: i32 = -160;
const STAT_BASE: i32 = -208;

fn prologue(asm: &mut Assembler, frame: i32) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, frame);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

pub fn mmap_open(asm: &mut Assembler) {
    let fail = asm.label();
    let fail_fd = asm.label();
    prologue(asm, FRAME_MMAP);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rsi);
    asm.mov_imm64(Reg::Rdi, AT_FDCWD);
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::Rdx, FILE_MODE_READ);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_imm64(Reg::Rax, SYS_OPENAT);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 0);
    asm.jump_if(Cond::Less, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_reg(Reg::Rdi, Reg::Rax);
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, STAT_BASE));
    asm.mov_imm64(Reg::Rax, SYS_FSTAT);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 0);
    asm.jump_if(Cond::Less, fail_fd);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, STAT_SIZE_OFFSET));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::LessEqual, fail_fd);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::R10);
    asm.mov_imm64(Reg::Rdi, 0);
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, -32));
    asm.mov_imm64(Reg::Rdx, PROT_READ);
    asm.mov_imm64(Reg::R10, MAP_PRIVATE);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -24));
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_imm64(Reg::Rax, SYS_MMAP);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 0);
    asm.jump_if(Cond::Less, fail_fd);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::Rax);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -24));
    asm.mov_imm64(Reg::Rax, SYS_CLOSE);
    asm.syscall();
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, -32));
    asm.mov_mem_reg(Mem::new(Reg::R10, 0), Reg::R11);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -40));
    epilogue(asm);
    asm.bind(fail_fd);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -24));
    asm.mov_imm64(Reg::Rax, SYS_CLOSE);
    asm.syscall();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
}

pub fn mmap_close(asm: &mut Assembler) {
    let done = asm.label();
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Equal, done);
    asm.mov_imm64(Reg::Rax, SYS_MUNMAP);
    asm.syscall();
    asm.bind(done);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

fn increment(asm: &mut Assembler, offset: i32) {
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, offset));
    asm.inc(Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, offset), Reg::Rax);
}

pub fn bsp_run(asm: &mut Assembler) {
    let outer = asm.label();
    let inner = asm.label();
    let next_tick = asm.label();
    let done = asm.label();
    prologue(asm, FRAME_BSP);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rsi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::Rcx);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -48), 0);
    asm.bind(outer);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -48));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -16));
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R10);
    asm.jump_if(Cond::GreaterEqual, done);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -40), 0);
    asm.bind(inner);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -40));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R10);
    asm.jump_if(Cond::GreaterEqual, next_tick);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -40));
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, -24));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -32));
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
