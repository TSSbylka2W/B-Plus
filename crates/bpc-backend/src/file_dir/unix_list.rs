use super::sort::{self, COUNT, TABLE, TOTAL_BYTES};
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift};

const FRAME: i32 = 16656;
const DIRBUF_BASE: i32 = -16656;
const DIRBUF_SIZE: u64 = 16384;
const PATH: i32 = -80;
const FD: i32 = -88;
const BUF_BYTES: i32 = -96;
const BUF_POS: i32 = -104;
const ENTRY_INDEX: i32 = -112;
const NAMES_CURSOR: i32 = -120;
const STAT_BASE: i32 = -272;
const STAT_MODE: i32 = STAT_BASE + 24;
const SYS_GETDENTS64: u64 = 217;
const SYS_OPENAT: u64 = 257;
const SYS_CLOSE: u64 = 3;
const SYS_LSEEK: u64 = 8;
const SYS_NEWFSTATAT: u64 = 262;
const AT_FDCWD: u64 = u64::MAX - 99;
const AT_SYMLINK_NOFOLLOW: u64 = 0x100;
const O_DIRECTORY: u64 = 0x10000;
const DT_UNKNOWN: i32 = 0;
const DT_REG: i32 = 8;
const FILE_TYPE_MASK: i32 = 0o170_000;
const REGULAR_TYPE: i32 = 0o100_000;
const DIRENT_TYPE: i32 = 18;
const DIRENT_RECLEN: i32 = 16;
const DIRENT_NAME: i32 = 19;

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

fn getdents(asm: &mut Assembler, round: usize, fail: usize, done: usize) {
    asm.bind(round);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, FD));
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, DIRBUF_BASE));
    asm.mov_imm64(Reg::Rdx, DIRBUF_SIZE);
    asm.mov_imm64(Reg::Rax, SYS_GETDENTS64);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 0);
    asm.jump_if(Cond::Less, fail);
    asm.jump_if(Cond::Equal, done);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, BUF_BYTES), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, BUF_POS), Reg::Rax);
}

fn entry_pointer(asm: &mut Assembler, dest: Reg, scratch: Reg) {
    asm.mov_reg_mem(dest, Mem::new(Reg::Rbp, BUF_POS));
    asm.lea(scratch, Mem::new(Reg::Rbp, DIRBUF_BASE));
    asm.alu_reg(AluOp::Add, dest, scratch);
}

fn advance_entry(asm: &mut Assembler, entry_reg: Reg, pos_reg: Reg) {
    asm.movzx16_mem(Reg::R11, Mem::new(entry_reg, DIRENT_RECLEN));
    asm.alu_reg(AluOp::Add, pos_reg, Reg::R11);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, BUF_POS), pos_reg);
}

fn require_regular(asm: &mut Assembler, skip: usize) {
    let regular = asm.label();
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::R10, DIRENT_TYPE));
    asm.alu_imm32(AluOp::Compare, Reg::R11, DT_REG);
    asm.jump_if(Cond::Equal, regular);
    asm.alu_imm32(AluOp::Compare, Reg::R11, DT_UNKNOWN);
    asm.jump_if(Cond::NotEqual, skip);
    asm.mov_reg(Reg::R9, Reg::R10);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, FD));
    asm.lea(Reg::Rsi, Mem::new(Reg::R10, DIRENT_NAME));
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, STAT_BASE));
    asm.mov_imm64(Reg::R10, AT_SYMLINK_NOFOLLOW);
    asm.mov_imm64(Reg::Rax, SYS_NEWFSTATAT);
    asm.syscall();
    asm.mov_reg(Reg::R10, Reg::R9);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, skip);
    asm.mov32_mem(Reg::R11, Mem::new(Reg::Rbp, STAT_MODE));
    asm.alu_imm32(AluOp::And, Reg::R11, FILE_TYPE_MASK);
    asm.alu_imm32(AluOp::Compare, Reg::R11, REGULAR_TYPE);
    asm.jump_if(Cond::NotEqual, skip);
    asm.bind(regular);
}

fn count_entries(asm: &mut Assembler, fail: usize, done: usize) {
    let round = asm.label();
    let entry = asm.label();
    let scan = asm.label();
    let found = asm.label();
    getdents(asm, round, fail, done);
    asm.bind(entry);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, BUF_POS));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, BUF_BYTES));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::AboveEqual, round);
    entry_pointer(asm, Reg::R10, Reg::R11);
    advance_entry(asm, Reg::R10, Reg::R8);
    require_regular(asm, entry);
    asm.lea(Reg::R8, Mem::new(Reg::R10, DIRENT_NAME));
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
    asm.jump(entry);
}

fn fill_entries(asm: &mut Assembler, fail: usize, done: usize) {
    let round = asm.label();
    let entry = asm.label();
    let scan = asm.label();
    let found = asm.label();
    let copy = asm.label();
    let copied = asm.label();
    getdents(asm, round, fail, done);
    asm.bind(entry);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, BUF_POS));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, BUF_BYTES));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::AboveEqual, round);
    entry_pointer(asm, Reg::R10, Reg::R11);
    advance_entry(asm, Reg::R10, Reg::R8);
    require_regular(asm, entry);
    asm.lea(Reg::R8, Mem::new(Reg::R10, DIRENT_NAME));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R11, Mem::with_index(Reg::R8, Reg::Rdx, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, found);
    asm.inc(Reg::Rdx);
    asm.jump(scan);
    asm.bind(found);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, ENTRY_INDEX));
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, COUNT));
    asm.alu_reg(AluOp::Compare, Reg::R10, Reg::R11);
    asm.jump_if(Cond::AboveEqual, entry);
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
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, TABLE));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, ENTRY_INDEX));
    asm.mov_reg(Reg::Rax, Reg::R10);
    asm.shift_imm8(Shift::Left, Reg::Rax, 4);
    asm.alu_reg(AluOp::Add, Reg::R11, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::R11, 0), Reg::R9);
    asm.mov_mem_reg(Mem::new(Reg::R11, 8), Reg::Rdx);
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, NAMES_CURSOR), Reg::R9);
    asm.inc(Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, ENTRY_INDEX), Reg::R10);
    asm.jump(entry);
}

pub fn file_list(asm: &mut Assembler, layout: &mut Layout) {
    let empty = layout.string_label(asm, b"");
    let alloc = layout.alloc();
    let close_empty = asm.label();
    let empty_return = asm.label();
    let counted = asm.label();
    let filled = asm.label();
    let compare = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, PATH), Reg::Rdi);
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Equal, empty_return);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::Rdi, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, empty_return);
    asm.mov_imm64(Reg::Rdi, AT_FDCWD);
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, PATH));
    asm.mov_imm64(Reg::Rdx, O_DIRECTORY);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_imm64(Reg::Rax, SYS_OPENAT);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 0);
    asm.jump_if(Cond::Less, empty_return);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, FD), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, COUNT), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, TOTAL_BYTES), Reg::Rax);
    count_entries(asm, close_empty, counted);
    asm.bind(counted);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, COUNT));
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Equal, close_empty);
    asm.mov_reg(Reg::Rdi, Reg::R8);
    asm.shift_imm8(Shift::Left, Reg::Rdi, 4);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, TOTAL_BYTES));
    asm.alu_reg(AluOp::Add, Reg::Rdi, Reg::R9);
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
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, FD));
    asm.mov_imm64(Reg::Rsi, 0);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::Rax, SYS_LSEEK);
    asm.syscall();
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 0);
    asm.jump_if(Cond::Less, close_empty);
    fill_entries(asm, close_empty, filled);
    asm.bind(filled);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, ENTRY_INDEX));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, COUNT));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::R9);
    asm.jump_if(Cond::NotEqual, close_empty);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, FD));
    asm.mov_imm64(Reg::Rax, SYS_CLOSE);
    asm.syscall();
    sort::emit_shell_sort(asm, compare);
    sort::emit_join(asm, Reg::Rdi, alloc, empty_return);
    epilogue(asm);
    asm.bind(close_empty);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, FD));
    asm.mov_imm64(Reg::Rax, SYS_CLOSE);
    asm.syscall();
    asm.bind(empty_return);
    asm.mov_imm_label(Reg::Rax, empty);
    epilogue(asm);
    sort::emit_compare(asm, compare);
}
