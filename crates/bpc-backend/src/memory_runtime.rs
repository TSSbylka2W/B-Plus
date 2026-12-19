use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

pub fn arena_alloc(asm: &mut Assembler) {
    let fail = asm.label();
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rsi, 0));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R8, Reg::Rdx);
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::Rcx);
    asm.jump_if(Cond::Above, fail);
    asm.mov_reg(Reg::R9, Reg::Rcx);
    asm.alu_reg(AluOp::Subtract, Reg::R9, Reg::Rdx);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R9);
    asm.jump_if(Cond::Above, fail);
    asm.mov_reg(Reg::R8, Reg::Rdi);
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::Rax);
    asm.mov_reg(Reg::R9, Reg::Rax);
    asm.alu_reg(AluOp::Add, Reg::R9, Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rsi, 0), Reg::R9);
    asm.mov_reg(Reg::Rax, Reg::R8);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn mem_alloc(asm: &mut Assembler, alloc: usize) {
    let positive = asm.label();
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Greater, positive);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
    asm.bind(positive);
    asm.call_label(alloc);
    asm.ret();
}

pub fn mem_free(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn mem_free_secret(asm: &mut Assembler) {
    let fail = asm.label();
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::Equal, fail);
    asm.test(Reg::Rsi, Reg::Rsi);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::Rcx, Reg::Rsi);
    asm.zero_reg(Reg::Rax);
    asm.rep_stosb();
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_mark_secret(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn mem_const_eq(asm: &mut Assembler) {
    let fail = asm.label();
    let loop_label = asm.label();
    let done_loop = asm.label();
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::Less, fail);
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_reg(Reg::R9, Reg::Rdi);
    asm.mov_reg(Reg::R10, Reg::Rsi);
    asm.mov_reg(Reg::R11, Reg::Rdx);
    asm.bind(loop_label);
    asm.test(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, done_loop);
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::R9, 0));
    asm.movzx8_mem(Reg::Rcx, Mem::new(Reg::R10, 0));
    asm.alu_reg(AluOp::Xor, Reg::Rax, Reg::Rcx);
    asm.alu_reg(AluOp::Or, Reg::R8, Reg::Rax);
    asm.inc(Reg::R9);
    asm.inc(Reg::R10);
    asm.dec(Reg::R11);
    asm.jump(loop_label);
    asm.bind(done_loop);
    asm.test(Reg::R8, Reg::R8);
    asm.setcc(Cond::Equal, Reg::Rax);
    asm.movzx8(Reg::Rax, Reg::Rax);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn mem_copy(asm: &mut Assembler) {
    let loop_label = asm.label();
    let done = asm.label();
    let fail = asm.label();
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R8, Reg::Rdi);
    asm.mov_reg(Reg::R9, Reg::Rsi);
    asm.mov_reg(Reg::R10, Reg::Rdx);
    asm.bind(loop_label);
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, done);
    asm.movzx8_mem(Reg::R11, Mem::new(Reg::R9, 0));
    asm.mov_mem_reg8(Mem::new(Reg::R8, 0), Reg::R11);
    asm.inc(Reg::R8);
    asm.inc(Reg::R9);
    asm.dec(Reg::R10);
    asm.jump(loop_label);
    asm.bind(done);
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_set(asm: &mut Assembler) {
    let loop_label = asm.label();
    let done = asm.label();
    let fail = asm.label();
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R8, Reg::Rdi);
    asm.mov_reg(Reg::R9, Reg::Rdx);
    asm.bind(loop_label);
    asm.test(Reg::R9, Reg::R9);
    asm.jump_if(Cond::Equal, done);
    asm.mov_mem_reg8(Mem::new(Reg::R8, 0), Reg::Rsi);
    asm.inc(Reg::R8);
    asm.dec(Reg::R9);
    asm.jump(loop_label);
    asm.bind(done);
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_read_u8(asm: &mut Assembler) {
    let fail = asm.label();
    asm.test(Reg::Rsi, Reg::Rsi);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R8, Reg::Rdi);
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::Rsi);
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::R8, 0));
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_write_u8(asm: &mut Assembler) {
    let fail = asm.label();
    asm.test(Reg::Rsi, Reg::Rsi);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R8, Reg::Rdi);
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::Rsi);
    asm.mov_mem_reg8(Mem::new(Reg::R8, 0), Reg::Rdx);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_read_i64(asm: &mut Assembler) {
    let fail = asm.label();
    asm.test(Reg::Rsi, Reg::Rsi);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R8, Reg::Rdi);
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::Rsi);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::R8, 0));
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn mem_write_i64(asm: &mut Assembler) {
    let fail = asm.label();
    asm.test(Reg::Rsi, Reg::Rsi);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R8, Reg::Rdi);
    asm.alu_reg(AluOp::Add, Reg::R8, Reg::Rsi);
    asm.mov_mem_reg(Mem::new(Reg::R8, 0), Reg::Rdx);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}
