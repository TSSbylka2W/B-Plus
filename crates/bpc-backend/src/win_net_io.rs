use crate::imports::Imports;
use crate::win_net::{check_int_error, epilogue, fail, normalize_int, prologue};
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

fn fast_int_call(asm: &mut Assembler, import: usize) {
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 40);
    asm.mov_imm64(Reg::R9, 0);
    asm.call_import(import);
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 40);
    normalize_int(asm);
    asm.ret();
}

pub fn send(asm: &mut Assembler, imports: &Imports) {
    fast_int_call(asm, imports.send);
}

pub fn recv(asm: &mut Assembler, imports: &Imports) {
    let timeout = asm.label();
    let failed = asm.label();
    let done = asm.label();
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 40);
    asm.mov_imm64(Reg::R9, 0);
    asm.call_import(imports.recv);
    asm.movsxd_reg(Reg::Rax, Reg::Rax);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotSign, done);
    asm.call_import(imports.wsa_get_last_error);
    asm.movsxd_reg(Reg::Rax, Reg::Rax);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 10_035);
    asm.jump_if(Cond::Equal, timeout);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 10_060);
    asm.jump_if(Cond::Equal, timeout);
    asm.bind(failed);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.jump(done);
    asm.bind(timeout);
    asm.mov_imm64(Reg::Rax, (-2_i64).cast_unsigned());
    asm.bind(done);
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 40);
    asm.ret();
}

pub fn close(asm: &mut Assembler, imports: &Imports) {
    prologue(asm);
    asm.call_import(imports.closesocket);
    normalize_int(asm);
    epilogue(asm);
}

pub fn local_port(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -24), 16);
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, -24));
    asm.call_import(imports.getsockname);
    check_int_error(asm, fail_label);
    asm.movzx16_mem(Reg::Rax, Mem::new(Reg::Rbp, -14));
    asm.rol16_8(Reg::Rax);
    epilogue(asm);
    fail(asm, fail_label);
}

pub fn set_nonblocking(asm: &mut Assembler, imports: &Imports) {
    prologue(asm);
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.setcc(Cond::NotEqual, Reg::Rax);
    asm.movzx8(Reg::Rax, Reg::Rax);
    asm.mov_mem_reg32(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_imm64(Reg::Rdx, 0x8004_667E);
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, -24));
    asm.call_import(imports.ioctlsocket);
    normalize_int(asm);
    epilogue(asm);
}

pub fn set_timeout(asm: &mut Assembler, imports: &Imports) {
    let fail_label = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdx);
    for optname in [0x1006_u64, 0x1005_u64] {
        asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
        asm.mov_imm64(Reg::Rdx, 0xFFFF);
        asm.mov_imm64(Reg::R8, optname);
        asm.lea(Reg::R9, Mem::new(Reg::Rbp, -16));
        asm.mov_mem_imm32(Mem::new(Reg::Rsp, 32), 4);
        asm.call_import(imports.setsockopt);
        check_int_error(asm, fail_label);
    }
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
    fail(asm, fail_label);
}
