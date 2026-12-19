use crate::imports::Imports;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME: i32 = 96;
const PENDING: i32 = 997;
const INVALID_HANDLE: u64 = u64::MAX;

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

pub fn create(asm: &mut Assembler, imports: &Imports) {
    prologue(asm);
    asm.mov_imm64(Reg::Rcx, INVALID_HANDLE);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
    asm.call_import(imports.create_iocp);
    let ok = asm.label();
    let done = asm.label();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, ok);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.jump(done);
    asm.bind(ok);
    asm.bind(done);
    epilogue(asm);
}

pub fn associate(asm: &mut Assembler, imports: &Imports) {
    let ok = asm.label();
    let done = asm.label();
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_imm64(Reg::R9, 0);
    asm.call_import(imports.create_iocp);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, ok);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.jump(done);
    asm.bind(ok);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::Rdx, 1);
    asm.call_import(imports.set_completion_modes);
    asm.test(Reg::Rax, Reg::Rax);
    let failed = asm.label();
    asm.jump_if(Cond::Equal, failed);
    asm.mov_imm64(Reg::Rax, 0);
    asm.jump(done);
    asm.bind(failed);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.bind(done);
    epilogue(asm);
}

fn completion_result(asm: &mut Assembler, imports: &Imports) {
    let pending = asm.label();
    let failed = asm.label();
    let is_pending = asm.label();
    let done = asm.label();
    asm.movsxd_reg(Reg::Rax, Reg::Rax);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, pending);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -8));
    asm.alu_imm32(AluOp::Add, Reg::Rax, 2);
    asm.jump(done);
    asm.bind(pending);
    asm.call_import(imports.wsa_get_last_error);
    asm.movsxd_reg(Reg::Rax, Reg::Rax);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, PENDING);
    asm.jump_if(Cond::Equal, is_pending);
    asm.bind(failed);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.jump(done);
    asm.bind(is_pending);
    asm.mov_imm64(Reg::Rax, u64::MAX - 1);
    asm.bind(done);
    epilogue(asm);
}

pub fn recv(asm: &mut Assembler, imports: &Imports) {
    prologue(asm);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::R10);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -16), 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::R8);
    asm.mov_imm64(Reg::R8, 1);
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -8));
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -32));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 40), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 48), Reg::Rax);
    asm.call_import(imports.wsarecv);
    completion_result(asm, imports);
}

pub fn send(asm: &mut Assembler, imports: &Imports) {
    prologue(asm);
    asm.mov_imm64(Reg::R10, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::R8);
    asm.mov_imm64(Reg::R8, 1);
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -32));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 40), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 48), Reg::Rax);
    asm.call_import(imports.wsasend);
    completion_result(asm, imports);
}

pub fn wait(asm: &mut Assembler, imports: &Imports) {
    prologue(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::R8);
    asm.mov_reg(Reg::R10, Reg::Rdx);
    asm.mov_imm64(Reg::R11, 0);
    asm.mov_mem_reg(Mem::new(Reg::R10, 0), Reg::R11);
    asm.lea(Reg::R8, Mem::new(Reg::Rdx, 8));
    asm.lea(Reg::R9, Mem::new(Reg::Rdx, 16));
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.get_queued_completion);
    let success = asm.label();
    let done = asm.label();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, success);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -24), 0);
    asm.call_import(imports.get_last_error);
    asm.movsxd_reg(Reg::Rax, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.jump(done);
    asm.bind(success);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -24), 0);
    asm.mov_imm64(Reg::Rax, 1);
    asm.bind(done);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, -24));
    asm.mov_mem_reg(Mem::new(Reg::R10, 24), Reg::R11);
    epilogue(asm);
}
