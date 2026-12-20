use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift};

pub const CTX_FD: i32 = 120;
pub const CTX_SQ_RING: i32 = 128;
pub const CTX_CQ_RING: i32 = 136;
pub const CTX_SQES: i32 = 144;
const CTX_SQ_RING_SZ: i32 = 152;
const CTX_CQ_RING_SZ: i32 = 160;
const CTX_SQES_SZ: i32 = 168;
pub const PARAM_SQ_ENTRIES: i32 = 0;
pub const PARAM_CQ_ENTRIES: i32 = 4;
pub const PARAM_FEATURES: i32 = 20;
pub const PARAM_SQ_TAIL: i32 = 44;
pub const PARAM_SQ_MASK: i32 = 48;
pub const PARAM_SQ_ARRAY: i32 = 64;
pub const PARAM_CQ_HEAD: i32 = 80;
pub const PARAM_CQ_TAIL: i32 = 84;
pub const PARAM_CQES: i32 = 100;
pub const ERROR_RESULT: u64 = u64::MAX;
const PAGE_BYTES: u64 = 4096;
const MAP_PRIVATE_ANONYMOUS: u64 = 0x22;
const MAP_SHARED_POPULATE: u64 = 0x8001;
const PROT_READ_WRITE: u64 = 3;
const OFFSET_CQ_RING: u64 = 0x0800_0000;
const OFFSET_SQES: u64 = 0x1000_0000;
const SYS_CLOSE: u64 = 3;
const SYS_MMAP: u64 = 9;
const SYS_MUNMAP: u64 = 11;
const SYS_IO_URING_SETUP: u64 = 425;
const FEATURE_SINGLE_MMAP: i32 = 1;

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

fn map_region(asm: &mut Assembler, size_slot: i32, offset: u64, fail: usize) {
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::R11, size_slot));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::R11, CTX_FD));
    asm.mov_imm64(Reg::Rdi, 0);
    asm.mov_imm64(Reg::Rdx, PROT_READ_WRITE);
    asm.mov_imm64(Reg::R10, MAP_SHARED_POPULATE);
    asm.mov_imm64(Reg::R9, offset);
    asm.mov_imm64(Reg::Rax, SYS_MMAP);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, fail);
}

fn parse_sizes(asm: &mut Assembler) {
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov32_mem(Reg::Rax, Mem::new(Reg::R10, PARAM_SQ_ENTRIES));
    asm.shift_imm8(Shift::Left, Reg::Rax, 2);
    asm.mov32_mem(Reg::Rcx, Mem::new(Reg::R10, PARAM_SQ_ARRAY));
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_SQ_RING_SZ), Reg::Rax);
    asm.mov32_mem(Reg::Rax, Mem::new(Reg::R10, PARAM_CQ_ENTRIES));
    asm.shift_imm8(Shift::Left, Reg::Rax, 4);
    asm.mov32_mem(Reg::Rcx, Mem::new(Reg::R10, PARAM_CQES));
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_CQ_RING_SZ), Reg::Rax);
    asm.mov32_mem(Reg::Rax, Mem::new(Reg::R10, PARAM_SQ_ENTRIES));
    asm.shift_imm8(Shift::Left, Reg::Rax, 6);
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_SQES_SZ), Reg::Rax);
}

fn map_single_ring(asm: &mut Assembler, fail: usize) {
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::R10, CTX_SQ_RING_SZ));
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::R10, CTX_CQ_RING_SZ));
    let keep = asm.label();
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rcx);
    asm.jump_if(Cond::AboveEqual, keep);
    asm.mov_reg(Reg::Rax, Reg::Rcx);
    asm.bind(keep);
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_SQ_RING_SZ), Reg::Rax);
    asm.mov_imm64(Reg::Rcx, 0);
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_CQ_RING_SZ), Reg::Rcx);
    map_region(asm, CTX_SQ_RING_SZ, 0, fail);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_SQ_RING), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_CQ_RING), Reg::Rax);
}

fn map_rings(asm: &mut Assembler, fail: usize) {
    let single = asm.label();
    let done = asm.label();
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov32_mem(Reg::Rax, Mem::new(Reg::R10, PARAM_FEATURES));
    asm.test_imm32(Reg::Rax, FEATURE_SINGLE_MMAP);
    asm.jump_if(Cond::NotEqual, single);
    map_region(asm, CTX_SQ_RING_SZ, 0, fail);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_SQ_RING), Reg::Rax);
    map_region(asm, CTX_CQ_RING_SZ, OFFSET_CQ_RING, fail);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_CQ_RING), Reg::Rax);
    asm.jump(done);
    asm.bind(single);
    map_single_ring(asm, fail);
    asm.bind(done);
    map_region(asm, CTX_SQES_SZ, OFFSET_SQES, fail);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_SQES), Reg::Rax);
}

fn unmap_region(asm: &mut Assembler, pointer_slot: i32, size_slot: i32) {
    let skip = asm.label();
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::R11, pointer_slot));
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Equal, skip);
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::R11, size_slot));
    asm.test(Reg::Rsi, Reg::Rsi);
    asm.jump_if(Cond::Equal, skip);
    asm.mov_imm64(Reg::Rax, SYS_MUNMAP);
    asm.syscall();
    asm.bind(skip);
}

fn release_mappings(asm: &mut Assembler) {
    unmap_region(asm, CTX_SQES, CTX_SQES_SZ);
    unmap_region(asm, CTX_CQ_RING, CTX_CQ_RING_SZ);
    unmap_region(asm, CTX_SQ_RING, CTX_SQ_RING_SZ);
    let skip_close = asm.label();
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::R11, CTX_FD));
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Less, skip_close);
    asm.mov_imm64(Reg::Rax, SYS_CLOSE);
    asm.syscall();
    asm.bind(skip_close);
}

fn release_context(asm: &mut Assembler, result: u64) {
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::Rsi, PAGE_BYTES);
    asm.mov_imm64(Reg::Rax, SYS_MUNMAP);
    asm.syscall();
    asm.mov_imm64(Reg::Rax, result);
    epilogue(asm);
}

pub fn create(asm: &mut Assembler) {
    let invalid = asm.label();
    let setup_failed = asm.label();
    let cleanup_failed = asm.label();
    prologue(asm);
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::LessEqual, invalid);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdi);
    asm.mov_imm64(Reg::Rdi, 0);
    asm.mov_imm64(Reg::Rsi, PAGE_BYTES);
    asm.mov_imm64(Reg::Rdx, PROT_READ_WRITE);
    asm.mov_imm64(Reg::R10, MAP_PRIVATE_ANONYMOUS);
    asm.mov_imm64(Reg::R8, ERROR_RESULT);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_imm64(Reg::Rax, SYS_MMAP);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, invalid);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rax);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::Rax, SYS_IO_URING_SETUP);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, setup_failed);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg(Mem::new(Reg::R10, CTX_FD), Reg::Rax);
    parse_sizes(asm);
    map_rings(asm, cleanup_failed);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -8));
    epilogue(asm);
    asm.bind(invalid);
    asm.mov_imm64(Reg::Rax, ERROR_RESULT);
    epilogue(asm);
    asm.bind(setup_failed);
    release_context(asm, ERROR_RESULT);
    asm.bind(cleanup_failed);
    release_mappings(asm);
    release_context(asm, ERROR_RESULT);
}

pub fn close(asm: &mut Assembler) {
    let invalid = asm.label();
    let done = asm.label();
    prologue(asm);
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::LessEqual, invalid);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    release_mappings(asm);
    release_context(asm, 0);
    asm.bind(invalid);
    asm.mov_imm64(Reg::Rax, ERROR_RESULT);
    asm.bind(done);
    epilogue(asm);
}
