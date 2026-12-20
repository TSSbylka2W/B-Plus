use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const AF_PACKET: u64 = 17;
const SOCK_RAW: u64 = 3;
const ETH_P_ALL_BE: u64 = 0x0300;
const SOCKADDR_HEAD: i32 = 0x0300_0011;

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 112);
}

fn fail(asm: &mut Assembler, label: usize) {
    asm.bind(label);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.leave();
    asm.ret();
}

fn check_negative(asm: &mut Assembler, label: usize) {
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, label);
}

fn check_handle(asm: &mut Assembler, fail_label: usize) {
    asm.alu_imm32(AluOp::Compare, Reg::Rdi, 2);
    asm.jump_if(Cond::Less, fail_label);
}

fn check_buffer(asm: &mut Assembler, fail_label: usize) {
    asm.alu_imm32(AluOp::Compare, Reg::Rdx, 0);
    asm.jump_if(Cond::LessEqual, fail_label);
    asm.alu_imm32(AluOp::Compare, Reg::Rdx, 1024 * 1024);
    asm.jump_if(Cond::Greater, fail_label);
}

fn check_timeout(asm: &mut Assembler, fail_label: usize) {
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 0);
    asm.jump_if(Cond::LessEqual, fail_label);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 600_000);
    asm.jump_if(Cond::Greater, fail_label);
}

fn extract_fd(asm: &mut Assembler) {
    asm.alu_reg32(AluOp::And, Reg::Rdi, Reg::Rdi);
}

fn sockaddr_ll(asm: &mut Assembler, base: i32) {
    for offset in [0, 4, 8, 12, 16] {
        asm.mov_mem_imm32(Mem::new(Reg::Rbp, base + offset), 0);
    }
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, base), SOCKADDR_HEAD);
}

fn poll(asm: &mut Assembler, events: i32, fail_label: usize) {
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg32(Mem::new(Reg::Rbp, -48), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -44), events);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -42), 0);
    asm.lea(Reg::Rdi, Mem::new(Reg::Rbp, -48));
    asm.mov_imm64(Reg::Rsi, 1);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, -32));
    asm.mov_imm64(Reg::Rax, 7);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, fail_label);
    asm.movzx16_mem(Reg::Rax, Mem::new(Reg::Rbp, -42));
    asm.alu_imm32(AluOp::And, Reg::Rax, events);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 0);
    asm.jump_if(Cond::Equal, fail_label);
}

pub fn open(asm: &mut Assembler) {
    let fail_label = asm.label();
    let cleanup = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -16), -1);
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Less, cleanup);
    asm.mov_imm64(Reg::Rax, 41);
    asm.mov_imm64(Reg::Rdi, AF_PACKET);
    asm.mov_imm64(Reg::Rsi, SOCK_RAW);
    asm.mov_imm64(Reg::Rdx, ETH_P_ALL_BE);
    asm.syscall();
    check_negative(asm, cleanup);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rax);
    sockaddr_ll(asm, -64);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.mov_mem_reg32(Mem::new(Reg::Rbp, -60), Reg::Rcx);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -16));
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, -64));
    asm.mov_imm64(Reg::Rdx, 20);
    asm.mov_imm64(Reg::Rax, 49);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.shift_imm8(crate::x64::Shift::Left, Reg::Rcx, 32);
    asm.alu_reg(AluOp::Or, Reg::Rax, Reg::Rcx);
    asm.leave();
    asm.ret();
    asm.bind(fail_label);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -16));
    asm.alu_imm32(AluOp::Compare, Reg::Rdi, 0);
    asm.jump_if(Cond::Less, cleanup);
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    fail(asm, cleanup);
}

pub fn recv(asm: &mut Assembler) {
    let fail_label = asm.label();
    prologue(asm);
    check_handle(asm, fail_label);
    extract_fd(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rsi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::Rcx);
    check_buffer(asm, fail_label);
    check_timeout(asm, fail_label);
    poll(asm, 1, fail_label);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, -24));
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_imm64(Reg::Rax, 45);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.leave();
    asm.ret();
    fail(asm, fail_label);
}

pub fn send(asm: &mut Assembler) {
    let fail_label = asm.label();
    prologue(asm);
    check_handle(asm, fail_label);
    asm.mov_reg(Reg::Rax, Reg::Rdi);
    asm.shift_imm8(crate::x64::Shift::RightLogical, Reg::Rax, 32);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::Rax);
    extract_fd(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rsi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::Rcx);
    check_buffer(asm, fail_label);
    check_timeout(asm, fail_label);
    poll(asm, 4, fail_label);
    sockaddr_ll(asm, -80);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -40));
    asm.mov_mem_reg32(Mem::new(Reg::Rbp, -76), Reg::Rcx);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::Rsi, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, -24));
    asm.mov_imm64(Reg::R10, 0);
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, -80));
    asm.mov_imm64(Reg::R9, 20);
    asm.mov_imm64(Reg::Rax, 44);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.leave();
    asm.ret();
    fail(asm, fail_label);
}

pub fn close(asm: &mut Assembler) {
    let fail_label = asm.label();
    prologue(asm);
    check_handle(asm, fail_label);
    extract_fd(asm);
    asm.mov_imm64(Reg::Rax, 3);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
    fail(asm, fail_label);
}
