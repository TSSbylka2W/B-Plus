use super::asm::Assembler;
use super::reg::{Mem, Reg};

impl Assembler {
    pub fn cli(&mut self) {
        self.byte(0xFA);
    }

    pub fn sti(&mut self) {
        self.byte(0xFB);
    }

    pub fn hlt(&mut self) {
        self.byte(0xF4);
    }

    pub fn iretq(&mut self) {
        self.byte(0x48);
        self.byte(0xCF);
    }

    pub fn in_al_dx(&mut self) {
        self.byte(0xEC);
    }

    pub fn out_dx_al(&mut self) {
        self.byte(0xEE);
    }

    pub fn mov_reg8(&mut self, dest: Reg, source: Reg) {
        self.rex_byte_full(source.code(), 0, dest.code());
        self.byte(0x88);
        self.modrm(3, source.code(), dest.code());
    }

    pub fn mov_reg16(&mut self, dest: Reg, source: Reg) {
        self.byte(0x66);
        self.rex_opt(false, source.code(), 0, dest.code());
        self.byte(0x89);
        self.modrm(3, source.code(), dest.code());
    }

    pub fn lgdt_mem(&mut self, base: Reg) {
        self.rex_opt(false, 0, 0, base.code());
        self.byte(0x0F);
        self.byte(0x01);
        self.memory(2, Mem::new(base, 0));
    }

    pub fn lidt_mem(&mut self, base: Reg) {
        self.rex_opt(false, 0, 0, base.code());
        self.byte(0x0F);
        self.byte(0x01);
        self.memory(3, Mem::new(base, 0));
    }

    pub fn read_cr(&mut self, control: u8, dest: Reg) {
        self.rex_opt(false, 0, 0, dest.code());
        self.byte(0x0F);
        self.byte(0x20);
        self.modrm(3, usize::from(control), dest.code());
    }

    pub fn write_cr(&mut self, control: u8, source: Reg) {
        self.rex_opt(false, 0, 0, source.code());
        self.byte(0x0F);
        self.byte(0x22);
        self.modrm(3, usize::from(control), source.code());
    }
}
