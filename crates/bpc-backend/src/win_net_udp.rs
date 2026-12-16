use crate::imports::Imports;
use crate::win_net::{
    build_sockaddr, check_int_error, check_port, check_socket_error, epilogue, fail, normalize_int,
    prologue,
};
use crate::x64::{Assembler, Mem, Reg};

pub fn udp_bind(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    check_port(asm, Reg::Rcx, fail_label);
    build_sockaddr(asm, Reg::Rcx);
    asm.mov_imm64(Reg::Rcx, 2);
    asm.mov_imm64(Reg::Rdx, 2);
    asm.mov_imm64(Reg::R8, 17);
    asm.call_import(imports.socket);
    check_socket_error(asm, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::R8, 16);
    asm.call_import(imports.bind);
    check_int_error(asm, fail_label);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -24));
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn udp_send_to(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    check_port(asm, Reg::R9, fail_label);
    build_sockaddr(asm, Reg::R9);
    asm.mov_imm64(Reg::R9, 0);
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rsp, 40), 16);
    asm.call_import(imports.sendto);
    normalize_int(asm);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn udp_recv_from(asm: &mut Assembler, imports: &Imports) {
    prologue(asm);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_mem_imm32(Mem::new(Reg::Rsp, 32), 0);
    asm.mov_mem_imm32(Mem::new(Reg::Rsp, 40), 0);
    asm.call_import(imports.recvfrom);
    normalize_int(asm);
    epilogue(asm);
}
