use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
}

fn epilogue(asm: &mut Assembler) {
    asm.leave();
    asm.ret();
}

pub fn mem_alloc(asm: &mut Assembler, alloc: usize) {
    let positive = asm.label();
    prologue(asm);
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Greater, positive);
    asm.mov_imm64(Reg::Rax, 0);
    epilogue(asm);
    asm.bind(positive);
    asm.call_label(alloc);
    epilogue(asm);
}

pub fn mem_free(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn mem_copy(asm: &mut Assembler) {
    let loop_label = asm.label();
    let done = asm.label();
    let fail = asm.label();
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R9, Reg::Rcx);
    asm.mov_reg(Reg::R10, Reg::Rdx);
    asm.mov_reg(Reg::R11, Reg::R8);
    asm.bind(loop_label);
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, done);
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::R10, 0));
    asm.mov_mem_reg8(Mem::new(Reg::R9, 0), Reg::Rax);
    asm.inc(Reg::R9);
    asm.inc(Reg::R10);
    asm.dec(Reg::R11);
    asm.jump(loop_label);
    asm.bind(done);
    asm.mov_reg(Reg::Rax, Reg::R8);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_set(asm: &mut Assembler) {
    let loop_label = asm.label();
    let done = asm.label();
    let fail = asm.label();
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R9, Reg::Rcx);
    asm.mov_reg(Reg::R10, Reg::R8);
    asm.bind(loop_label);
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, done);
    asm.mov_mem_reg8(Mem::new(Reg::R9, 0), Reg::Rdx);
    asm.inc(Reg::R9);
    asm.dec(Reg::R10);
    asm.jump(loop_label);
    asm.bind(done);
    asm.mov_reg(Reg::Rax, Reg::R8);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_read_u8(asm: &mut Assembler) {
    let fail = asm.label();
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R8, Reg::Rcx);
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::Rdx);
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::R8, 0));
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_write_u8(asm: &mut Assembler) {
    let fail = asm.label();
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R9, Reg::Rcx);
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::Rdx);
    asm.mov_mem_reg8(Mem::new(Reg::R9, 0), Reg::R8);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_read_i64(asm: &mut Assembler) {
    let fail = asm.label();
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R8, Reg::Rcx);
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::Rdx);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::R8, 0));
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_write_i64(asm: &mut Assembler) {
    let fail = asm.label();
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R9, Reg::Rcx);
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::R9, 0), Reg::R8);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}
