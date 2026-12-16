use crate::imports::Imports;
use crate::win_net_io;
use crate::win_net_udp;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};
use bpc_hir::BuiltinFunction;

const FRAME: i32 = 96;

pub fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

pub fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

pub fn fail(asm: &mut Assembler, label: usize) {
    asm.bind(label);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    epilogue(asm);
}

pub fn normalize_raw(asm: &mut Assembler) {
    let ok = asm.label();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, ok);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.bind(ok);
}

pub fn normalize_int(asm: &mut Assembler) {
    asm.movsxd_reg(Reg::Rax, Reg::Rax);
    normalize_raw(asm);
}

pub fn check_int_error(asm: &mut Assembler, fail_label: usize) {
    asm.movsxd_reg(Reg::Rax, Reg::Rax);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, -1);
    asm.jump_if(Cond::Equal, fail_label);
}

pub fn check_socket_error(asm: &mut Assembler, fail_label: usize) {
    asm.alu_imm32(AluOp::Compare, Reg::Rax, -1);
    asm.jump_if(Cond::Equal, fail_label);
}

pub fn check_port(asm: &mut Assembler, reg: Reg, fail_label: usize) {
    asm.alu_imm32(AluOp::Compare, reg, 65535);
    asm.jump_if(Cond::Above, fail_label);
}

pub fn build_sockaddr(asm: &mut Assembler, port_reg: Reg) {
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -16), 2);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -8), 0);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -12), 0x0100_007F);
    asm.mov_reg(Reg::Rax, port_reg);
    asm.rol16_8(Reg::Rax);
    asm.mov_mem_reg16(Mem::new(Reg::Rbp, -14), Reg::Rax);
}

fn set_tcp_nodelay(asm: &mut Assembler, imports: &Imports, fd_slot: i32) {
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -32), 1);
    asm.mov_mem_imm32(Mem::new(Reg::Rsp, 32), 4);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, fd_slot));
    asm.mov_imm64(Reg::Rdx, 6);
    asm.mov_imm64(Reg::R8, 1);
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -32));
    asm.call_import(imports.setsockopt);
}

pub fn emit(asm: &mut Assembler, imports: &Imports, kind: BuiltinFunction) {
    match kind {
        BuiltinFunction::NetTcpListen => tcp_listen(asm, imports),
        BuiltinFunction::NetTcpAccept => tcp_accept(asm, imports),
        BuiltinFunction::NetTcpConnect => tcp_connect(asm, imports),
        BuiltinFunction::NetSend => win_net_io::send(asm, imports),
        BuiltinFunction::NetRecv => win_net_io::recv(asm, imports),
        BuiltinFunction::NetClose => win_net_io::close(asm, imports),
        BuiltinFunction::NetUdpBind => win_net_udp::udp_bind(asm, imports),
        BuiltinFunction::NetLocalPort => win_net_io::local_port(asm, imports),
        BuiltinFunction::NetUdpSendTo => win_net_udp::udp_send_to(asm, imports),
        BuiltinFunction::NetUdpRecvFrom => win_net_udp::udp_recv_from(asm, imports),
        BuiltinFunction::NetSetNonblocking => win_net_io::set_nonblocking(asm, imports),
        _ => {}
    }
}

fn tcp_listen(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    check_port(asm, Reg::Rcx, fail_label);
    build_sockaddr(asm, Reg::Rcx);
    asm.mov_imm64(Reg::Rcx, 2);
    asm.mov_imm64(Reg::Rdx, 1);
    asm.mov_imm64(Reg::R8, 6);
    asm.call_import(imports.socket);
    check_socket_error(asm, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::R8, 16);
    asm.call_import(imports.bind);
    check_int_error(asm, fail_label);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -24));
    asm.mov_imm64(Reg::Rdx, 128);
    asm.call_import(imports.listen);
    check_int_error(asm, fail_label);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -24));
    epilogue(asm);
    fail(asm, fail_label);
}

fn tcp_connect(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    check_port(asm, Reg::Rcx, fail_label);
    build_sockaddr(asm, Reg::Rcx);
    asm.mov_imm64(Reg::Rcx, 2);
    asm.mov_imm64(Reg::Rdx, 1);
    asm.mov_imm64(Reg::R8, 6);
    asm.call_import(imports.socket);
    check_socket_error(asm, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::R8, 16);
    asm.call_import(imports.connect);
    check_int_error(asm, fail_label);
    set_tcp_nodelay(asm, imports, -24);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -24));
    epilogue(asm);
    fail(asm, fail_label);
}

fn tcp_accept(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::R8, 0);
    asm.call_import(imports.accept);
    check_socket_error(asm, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    set_tcp_nodelay(asm, imports, -24);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -24));
    epilogue(asm);
    fail(asm, fail_label);
}
