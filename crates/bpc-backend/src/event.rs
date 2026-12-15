use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift};

pub const LINE_SIZE: usize = 256;

pub fn emit(
    asm: &mut Assembler,
    read_event: usize,
    read_line: usize,
    read_byte: usize,
    line: usize,
    byte_arg: Reg,
) {
    read_event_fn(asm, read_event, read_line);
    read_line_fn(asm, read_line, read_byte, line, byte_arg);
}

fn read_event_fn(asm: &mut Assembler, read_event: usize, read_line: usize) {
    let outer = asm.label();
    let compare = asm.label();
    let bytes = asm.label();
    let next = asm.label();
    let matched = asm.label();
    let eof = asm.label();
    asm.bind(read_event);
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::R11);
    asm.bind(outer);
    asm.call_label(read_line);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, eof);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.movzx8_mem(Reg::R8, Mem::new(Reg::Rax, 0));
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Equal, outer);
    asm.mov_imm64(Reg::R9, 0);
    asm.bind(compare);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -16));
    asm.alu_reg(AluOp::Compare, Reg::R9, Reg::Rcx);
    asm.jump_if(Cond::GreaterEqual, outer);
    asm.mov_reg(Reg::Rdx, Reg::R9);
    asm.mov_imm64(Reg::Rcx, 3);
    asm.shift_cl(Shift::Left, Reg::Rdx);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.alu_reg(AluOp::Add, Reg::Rdx, Reg::Rcx);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -24));
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rdx, 0));
    asm.bind(bytes);
    asm.movzx8_mem(Reg::R8, Mem::new(Reg::Rcx, 0));
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::Rdx, 0));
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::Rax);
    asm.jump_if(Cond::NotEqual, next);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Equal, matched);
    asm.inc(Reg::Rcx);
    asm.inc(Reg::Rdx);
    asm.jump(bytes);
    asm.bind(next);
    asm.inc(Reg::R9);
    asm.jump(compare);
    asm.bind(matched);
    asm.lea(Reg::Rax, Mem::new(Reg::R9, 1));
    asm.leave();
    asm.ret();
    asm.bind(eof);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}

fn read_line_fn(
    asm: &mut Assembler,
    read_line: usize,
    read_byte: usize,
    line: usize,
    byte_arg: Reg,
) {
    let scan = asm.label();
    let newline = asm.label();
    let strip = asm.label();
    let drop = asm.label();
    let term = asm.label();
    let lead = asm.label();
    let advance = asm.label();
    let eof = asm.label();
    let done = asm.label();
    asm.bind(read_line);
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rax);
    asm.bind(scan);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.alu_imm32(AluOp::Compare, Reg::R10, 255);
    asm.jump_if(Cond::GreaterEqual, term);
    asm.lea_rip(Reg::Rax, line);
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::R10);
    asm.mov_reg(byte_arg, Reg::Rax);
    asm.call_label(read_byte);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, eof);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.lea_rip(Reg::Rax, line);
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::R10);
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::Rax, 0));
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 10);
    asm.jump_if(Cond::Equal, newline);
    asm.inc(Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::R10);
    asm.jump(scan);
    asm.bind(newline);
    asm.bind(strip);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, term);
    asm.lea_rip(Reg::Rax, line);
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::R10);
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::Rax, -1));
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 13);
    asm.jump_if(Cond::Equal, drop);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 32);
    asm.jump_if(Cond::Equal, drop);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 9);
    asm.jump_if(Cond::Equal, drop);
    asm.jump(term);
    asm.bind(drop);
    asm.dec(Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::R10);
    asm.jump(strip);
    asm.bind(term);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.lea_rip(Reg::Rax, line);
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::R10);
    asm.mov_mem_imm8(Mem::new(Reg::Rax, 0), 0);
    asm.lea_rip(Reg::Rax, line);
    asm.bind(lead);
    asm.movzx8_mem(Reg::R8, Mem::new(Reg::Rax, 0));
    asm.alu_imm32(AluOp::Compare, Reg::R8, 32);
    asm.jump_if(Cond::Equal, advance);
    asm.alu_imm32(AluOp::Compare, Reg::R8, 9);
    asm.jump_if(Cond::NotEqual, done);
    asm.bind(advance);
    asm.inc(Reg::Rax);
    asm.jump(lead);
    asm.bind(done);
    asm.leave();
    asm.ret();
    asm.bind(eof);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, -8));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::NotEqual, term);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}
