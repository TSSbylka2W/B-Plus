use crate::x64::{Assembler, Mem, Reg};

pub fn read_u8(asm: &mut Assembler, address: Reg) {
    asm.movzx8_mem(Reg::Rax, Mem::new(address, 0));
    asm.ret();
}

pub fn read_u16(asm: &mut Assembler, address: Reg) {
    asm.movzx16_mem(Reg::Rax, Mem::new(address, 0));
    asm.ret();
}

pub fn read_u32(asm: &mut Assembler, address: Reg) {
    asm.mov32_mem(Reg::Rax, Mem::new(address, 0));
    asm.ret();
}

pub fn read_u64(asm: &mut Assembler, address: Reg) {
    asm.mov_reg_mem(Reg::Rax, Mem::new(address, 0));
    asm.ret();
}

pub fn write_u8(asm: &mut Assembler, address: Reg, value: Reg) {
    asm.mov_mem_reg8(Mem::new(address, 0), value);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn write_u16(asm: &mut Assembler, address: Reg, value: Reg) {
    asm.mov_mem_reg16(Mem::new(address, 0), value);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn write_u32(asm: &mut Assembler, address: Reg, value: Reg) {
    asm.mov_mem_reg32(Mem::new(address, 0), value);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn write_u64(asm: &mut Assembler, address: Reg, value: Reg) {
    asm.mov_mem_reg(Mem::new(address, 0), value);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}
