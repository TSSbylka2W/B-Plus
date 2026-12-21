use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

pub fn read_line(asm: &mut Assembler, layout: &mut Layout) {
    let empty = layout.string_label(asm, b"");
    let null = asm.label();
    let done = asm.label();
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
    asm.call_label(layout.read_line());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, null);
    asm.jump(done);
    asm.bind(null);
    asm.mov_imm_label(Reg::Rax, empty);
    asm.bind(done);
    asm.leave();
    asm.ret();
}

pub fn read_i64(asm: &mut Assembler, layout: &Layout) {
    let eof = asm.label();
    let digits = asm.label();
    let done = asm.label();
    let ready = asm.label();

    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
    asm.call_label(layout.read_line());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, eof);
    asm.mov_reg(Reg::R8, Reg::Rax);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_imm64(Reg::R10, 0);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::R8, 0));
    asm.alu_imm32(AluOp::Compare, Reg::R11, 45);
    asm.jump_if(Cond::NotEqual, digits);
    asm.mov_imm64(Reg::R10, 1);
    asm.inc(Reg::R8);
    asm.bind(digits);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::R8, 0));
    asm.alu_imm32(AluOp::Compare, Reg::R11, 48);
    asm.jump_if(Cond::Below, done);
    asm.alu_imm32(AluOp::Compare, Reg::R11, 57);
    asm.jump_if(Cond::Above, done);
    asm.alu_imm32(AluOp::Subtract, Reg::R11, 48);
    asm.mov_imm64(Reg::Rcx, 10);
    asm.imul(Reg::R9, Reg::Rcx);
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::R11);
    asm.inc(Reg::R8);
    asm.jump(digits);
    asm.bind(done);
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, ready);
    asm.neg(Reg::R9);
    asm.bind(ready);
    asm.mov_reg(Reg::Rax, Reg::R9);
    asm.leave();
    asm.ret();
    asm.bind(eof);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}
