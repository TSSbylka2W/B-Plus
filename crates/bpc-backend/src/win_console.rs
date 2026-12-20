use crate::imports::Imports;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

pub fn emit_abort(asm: &mut Assembler, imports: &Imports, label: usize, message: usize, len: u64) {
    asm.bind(label);
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 64);
    asm.mov_imm64(Reg::Rcx, u64::MAX - 11);
    asm.call_import(imports.get_std_handle);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea_rip(Reg::Rdx, message);
    asm.mov_imm64(Reg::R8, len);
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.write_file);
    asm.mov_imm64(Reg::Rcx, 134);
    asm.call_import(imports.exit_process);
    asm.leave();
    asm.ret();
}

pub fn emit_read_byte(asm: &mut Assembler, imports: &Imports, label: usize) {
    let none = asm.label();
    let ok = asm.label();
    asm.bind(label);
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 64);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_imm64(Reg::Rcx, u64::MAX - 9);
    asm.call_import(imports.get_std_handle);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::R8, 1);
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -16));
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.read_file);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, none);
    asm.jump_if(Cond::NotSign, ok);
    asm.jump(none);
    asm.bind(ok);
    asm.mov_imm64(Reg::Rax, 1);
    asm.leave();
    asm.ret();
    asm.bind(none);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}
