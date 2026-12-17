use crate::imports::Imports;
use crate::win_net::{build_sockaddr, check_socket_error, set_tcp_nodelay};
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME: i32 = 704;
const FD_COUNT: i32 = -616;
const FD_FIRST: i32 = -608;
const TIMEOUT_MS: i32 = -48;
const SOCKET_FD: i32 = -40;
const TEMP: i32 = -64;
const NEW_FD: i32 = -56;
const TIME_SEC: i32 = -72;
const TIME_USEC: i32 = -68;
const OPT_VALUE: i32 = -80;
const OPT_LEN: i32 = -76;
const FIONBIO: u64 = 0x8004_667E;
const SOL_SOCKET: u64 = 0xFFFF;
const SO_RCVTIMEO: u64 = 0x1006;
const SO_ERROR: u64 = 0x1007;
const WSAEWOULDBLOCK: i32 = 10035;
const WSAEINPROGRESS: i32 = 10036;
const MAX_TIMEOUT_MS: i32 = 600_000;

fn timeout_prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

fn timeout_epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

fn timeout_fail(asm: &mut Assembler, label: usize) {
    asm.bind(label);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    timeout_epilogue(asm);
}

fn set_nonblocking(
    asm: &mut Assembler,
    imports: &Imports,
    fd_slot: i32,
    mode: i32,
    fail_label: usize,
) {
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, TEMP), mode);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, fd_slot));
    asm.mov_imm64(Reg::Rdx, FIONBIO);
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, TEMP));
    asm.call_import(imports.ioctlsocket);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, fail_label);
}

fn build_timeval(asm: &mut Assembler, timeout_slot: i32) {
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, timeout_slot));
    asm.zero_reg(Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, 1000);
    asm.div(Reg::Rcx);
    asm.mov_mem_reg32(Mem::new(Reg::Rbp, TIME_SEC), Reg::Rax);
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, 1000);
    asm.imul(Reg::Rax, Reg::Rcx);
    asm.mov_mem_reg32(Mem::new(Reg::Rbp, TIME_USEC), Reg::Rax);
}

fn fill_fdset(asm: &mut Assembler, fd_slot: i32) {
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, FD_COUNT), 1);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, fd_slot));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, FD_FIRST), Reg::Rax);
}

fn close_then_fail(asm: &mut Assembler, imports: &Imports, fd_slot: i32, label: usize) {
    asm.bind(label);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, fd_slot));
    asm.call_import(imports.closesocket);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    timeout_epilogue(asm);
}

pub fn tcp_connect(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    let cleanup = asm.label();
    let wait = asm.label();
    let bad = asm.label();
    timeout_prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, SOCKET_FD), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, TIMEOUT_MS), Reg::Rdx);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 65_535);
    asm.jump_if(Cond::Above, fail_label);
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::LessEqual, fail_label);
    asm.alu_imm32(AluOp::Compare, Reg::Rdx, MAX_TIMEOUT_MS);
    asm.jump_if(Cond::Greater, fail_label);
    build_sockaddr(asm, Reg::Rcx);
    asm.mov_imm64(Reg::Rcx, 2);
    asm.mov_imm64(Reg::Rdx, 1);
    asm.mov_imm64(Reg::R8, 6);
    asm.call_import(imports.socket);
    check_socket_error(asm, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, SOCKET_FD), Reg::Rax);
    set_nonblocking(asm, imports, SOCKET_FD, 1, cleanup);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, SOCKET_FD));
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::R8, 16);
    asm.call_import(imports.connect);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, bad);
    asm.call_import(imports.wsa_get_last_error);
    asm.movsxd_reg(Reg::Rax, Reg::Rax);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, WSAEWOULDBLOCK);
    asm.jump_if(Cond::Equal, wait);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, WSAEINPROGRESS);
    asm.jump_if(Cond::NotEqual, cleanup);
    asm.bind(wait);
    fill_fdset(asm, SOCKET_FD);
    build_timeval(asm, TIMEOUT_MS);
    asm.mov_imm64(Reg::Rcx, 0);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, FD_COUNT));
    asm.mov_imm64(Reg::R9, 0);
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, TIME_SEC));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.select);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, cleanup);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, OPT_VALUE), 0);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, OPT_LEN), 4);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, SOCKET_FD));
    asm.mov_imm64(Reg::Rdx, SOL_SOCKET);
    asm.mov_imm64(Reg::R8, SO_ERROR);
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, OPT_VALUE));
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, OPT_LEN));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.getsockopt);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, cleanup);
    asm.mov32_mem(Reg::Rax, Mem::new(Reg::Rbp, OPT_VALUE));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, cleanup);
    asm.bind(bad);
    set_nonblocking(asm, imports, SOCKET_FD, 0, cleanup);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, SOCKET_FD));
    timeout_epilogue(asm);
    close_then_fail(asm, imports, SOCKET_FD, cleanup);
    timeout_fail(asm, fail_label);
}

fn read_listener_timeout(asm: &mut Assembler, imports: &Imports, fail_label: usize) {
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, OPT_VALUE), 0);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, OPT_LEN), 4);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, SOCKET_FD));
    asm.mov_imm64(Reg::Rdx, SOL_SOCKET);
    asm.mov_imm64(Reg::R8, SO_RCVTIMEO);
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, OPT_VALUE));
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, OPT_LEN));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.getsockopt);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, fail_label);
    asm.mov32_mem(Reg::Rax, Mem::new(Reg::Rbp, OPT_VALUE));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, TIMEOUT_MS), Reg::Rax);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, MAX_TIMEOUT_MS);
    asm.jump_if(Cond::Greater, fail_label);
}

pub fn tcp_accept(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    let restore_fail = asm.label();
    let accepted = asm.label();
    let cleanup_accepted = asm.label();
    let loop_label = asm.label();
    let infinite = asm.label();
    let do_select = asm.label();
    timeout_prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, SOCKET_FD), Reg::Rcx);
    read_listener_timeout(asm, imports, fail_label);
    set_nonblocking(asm, imports, SOCKET_FD, 1, fail_label);
    asm.bind(loop_label);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, SOCKET_FD));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::R8, 0);
    asm.call_import(imports.accept);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, -1);
    asm.jump_if(Cond::NotEqual, accepted);
    asm.call_import(imports.wsa_get_last_error);
    asm.movsxd_reg(Reg::Rax, Reg::Rax);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, WSAEWOULDBLOCK);
    asm.jump_if(Cond::NotEqual, restore_fail);
    fill_fdset(asm, SOCKET_FD);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, TIMEOUT_MS));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, infinite);
    build_timeval(asm, TIMEOUT_MS);
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, TIME_SEC));
    asm.jump(do_select);
    asm.bind(infinite);
    asm.mov_imm64(Reg::Rax, 0);
    asm.bind(do_select);
    asm.mov_imm64(Reg::Rcx, 0);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, FD_COUNT));
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.select);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, restore_fail);
    asm.jump(loop_label);
    asm.bind(accepted);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, NEW_FD), Reg::Rax);
    set_nonblocking(asm, imports, SOCKET_FD, 0, cleanup_accepted);
    set_tcp_nodelay(asm, imports, NEW_FD);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, NEW_FD));
    timeout_epilogue(asm);
    asm.bind(restore_fail);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, TEMP), 0);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, SOCKET_FD));
    asm.mov_imm64(Reg::Rdx, FIONBIO);
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, TEMP));
    asm.call_import(imports.ioctlsocket);
    timeout_fail(asm, fail_label);
    close_then_fail(asm, imports, NEW_FD, cleanup_accepted);
}
