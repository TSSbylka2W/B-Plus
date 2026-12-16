use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

fn emit_len(asm: &mut Assembler, source: Reg, dest: Reg) {
    let scan = asm.label();
    let done = asm.label();
    asm.mov_reg(Reg::R8, source);
    asm.mov_imm64(dest, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::R8, 0));
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, done);
    asm.inc(Reg::R8);
    asm.inc(dest);
    asm.jump(scan);
    asm.bind(done);
}

fn emit_copy(asm: &mut Assembler, source_frame: i32, len_frame: i32, dst: Reg) {
    let copy = asm.label();
    let done = asm.label();
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, source_frame));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, len_frame));
    asm.bind(copy);
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, done);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::R8, 0));
    asm.mov_mem_reg8(Mem::new(dst, 0), Reg::R11);
    asm.inc(Reg::R8);
    asm.inc(dst);
    asm.dec(Reg::R10);
    asm.jump(copy);
    asm.bind(done);
}

pub fn str_concat(asm: &mut Assembler, layout: &mut Layout) {
    let empty = layout.string_label(asm, b"");
    let alloc = layout.alloc();
    let allocated = asm.label();
    let fail_label = asm.label();

    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 64);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rsi);

    emit_len(asm, Reg::Rdi, Reg::R9);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::R9);
    emit_len(asm, Reg::Rsi, Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::R10);

    asm.mov_reg(Reg::Rdi, Reg::R9);
    asm.alu_reg(AluOp::Add, Reg::Rdi, Reg::R10);
    asm.inc(Reg::Rdi);
    asm.call_label(alloc);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, allocated);
    asm.jump(fail_label);
    asm.bind(allocated);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::Rax);
    asm.mov_reg(Reg::R9, Reg::Rax);

    emit_copy(asm, -8, -24, Reg::R9);
    emit_copy(asm, -16, -32, Reg::R9);
    asm.mov_mem_imm8(Mem::new(Reg::R9, 0), 0);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -40));
    asm.leave();
    asm.ret();
    asm.bind(fail_label);
    asm.mov_imm_label(Reg::Rax, empty);
    asm.leave();
    asm.ret();
}

pub fn i64_to_string(asm: &mut Assembler, layout: &mut Layout) {
    let empty = layout.string_label(asm, b"");
    let alloc = layout.alloc();
    let positive = asm.label();
    let digits = asm.label();
    let digits_done = asm.label();
    let sign_done = asm.label();
    let allocated = asm.label();
    let copy = asm.label();
    let copy_done = asm.label();
    let fail_label = asm.label();

    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 128);
    asm.mov_reg(Reg::R8, Reg::Rdi);
    asm.mov_imm64(Reg::R9, 0);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::NotSign, positive);
    asm.neg(Reg::R8);
    asm.mov_imm64(Reg::R9, 1);
    asm.bind(positive);
    asm.lea(Reg::R10, Mem::new(Reg::Rbp, -97));
    asm.mov_imm64(Reg::R11, 0);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::NotEqual, digits);
    asm.mov_imm64(Reg::Rax, u64::from(b'0'));
    asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rax);
    asm.dec(Reg::R10);
    asm.inc(Reg::R11);
    asm.jump(digits_done);
    asm.bind(digits);
    asm.mov_reg(Reg::Rax, Reg::R8);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::Rcx, 10);
    asm.div(Reg::Rcx);
    asm.alu_imm32(AluOp::Add, Reg::Rdx, i32::from(b'0'));
    asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rdx);
    asm.dec(Reg::R10);
    asm.inc(Reg::R11);
    asm.mov_reg(Reg::R8, Reg::Rax);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::NotEqual, digits);
    asm.bind(digits_done);
    asm.test(Reg::R9, Reg::R9);
    asm.jump_if(Cond::Equal, sign_done);
    asm.mov_imm64(Reg::Rax, u64::from(b'-'));
    asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rax);
    asm.dec(Reg::R10);
    asm.inc(Reg::R11);
    asm.bind(sign_done);
    asm.lea(Reg::Rax, Mem::new(Reg::R10, 1));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::R11);
    asm.mov_reg(Reg::Rdi, Reg::R11);
    asm.inc(Reg::Rdi);
    asm.call_label(alloc);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, allocated);
    asm.jump(fail_label);
    asm.bind(allocated);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_reg(Reg::R8, Reg::Rax);
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -16));
    asm.bind(copy);
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, copy_done);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::R9, 0));
    asm.mov_mem_reg8(Mem::new(Reg::R8, 0), Reg::R11);
    asm.inc(Reg::R8);
    asm.inc(Reg::R9);
    asm.dec(Reg::R10);
    asm.jump(copy);
    asm.bind(copy_done);
    asm.mov_mem_imm8(Mem::new(Reg::R8, 0), 0);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -24));
    asm.leave();
    asm.ret();
    asm.bind(fail_label);
    asm.mov_imm_label(Reg::Rax, empty);
    asm.leave();
    asm.ret();
}
