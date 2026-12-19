use crate::x64::{Assembler, Cond, Mem, Reg};

pub fn func_addr(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rcx);
    asm.ret();
}

pub fn atomic_load(asm: &mut Assembler) {
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rcx, 0));
    asm.ret();
}

pub fn atomic_store(asm: &mut Assembler) {
    asm.mov_mem_reg(Mem::new(Reg::Rcx, 0), Reg::Rdx);
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.ret();
}

pub fn atomic_add(asm: &mut Assembler) {
    asm.data(&[0xF0, 0x48, 0x0F, 0xC1, 0x11]);
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.ret();
}

pub fn atomic_cas(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rdx);
    asm.data(&[0xF0, 0x4C, 0x0F, 0xB1, 0x01]);
    asm.ret();
}

pub fn atomic_fence(asm: &mut Assembler) {
    asm.data(&[0x0F, 0xAE, 0xF0]);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn mutex_lock(asm: &mut Assembler) {
    let retry = asm.label();
    let done = asm.label();
    asm.mov_imm64(Reg::Rax, 0);
    asm.bind(retry);
    asm.mov_imm64(Reg::Rdx, 1);
    asm.data(&[0xF0, 0x48, 0x0F, 0xB1, 0x11]);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, done);
    asm.mov_imm64(Reg::Rax, 0);
    asm.jump(retry);
    asm.bind(done);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn mutex_unlock(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rcx, 0), Reg::Rax);
    asm.ret();
}
