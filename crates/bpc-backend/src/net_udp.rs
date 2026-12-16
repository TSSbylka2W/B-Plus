use crate::net_runtime::{
    build_sockaddr, check_negative, check_port, epilogue, fail, normalize, prologue,
};
use crate::x64::{Assembler, Mem, Reg};

pub fn udp_bind(asm: &mut Assembler) {
    let fail_label = asm.label();
    prologue(asm);
    check_port(asm, Reg::Rdi, fail_label);
    build_sockaddr(asm, Reg::Rdi);
    asm.mov_imm64(Reg::Rdi, 2);
    asm.mov_imm64(Reg::Rsi, 2);
    asm.mov_imm64(Reg::Rdx, 17);
    asm.mov_imm64(Reg::Rax, 41);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.mov_reg(Reg::R8, Reg::Rax);
    asm.mov_reg(Reg::Rdi, Reg::R8);
    asm.lea(Reg::Rsi, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::Rdx, 16);
    asm.mov_imm64(Reg::Rax, 49);
    asm.syscall();
    check_negative(asm, fail_label);
    asm.mov_reg(Reg::Rax, Reg::R8);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn udp_send_to(asm: &mut Assembler) {
    let fail_label = asm.label();
    prologue(asm);
    check_port(asm, Reg::Rcx, fail_label);
    build_sockaddr(asm, Reg::Rcx);
    asm.mov_imm64(Reg::R10, 0);
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::R9, 16);
    asm.mov_imm64(Reg::Rax, 44);
    asm.syscall();
    normalize(asm);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn udp_recv_from(asm: &mut Assembler) {
    prologue(asm);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_imm64(Reg::Rax, 45);
    asm.syscall();
    normalize(asm);
    epilogue(asm);
}
