use super::asm::{Assembler, low3};
use super::reg::{Mem, Reg};

impl Assembler {
    pub fn prefetch_mem(&mut self, mem: Mem, t0: bool) {
        let hint = if t0 { 1 } else { 2 };
        self.rex_opt(false, 0, mem.index_code(), mem.base.code());
        self.byte(0x0F);
        self.byte(0x18);
        self.memory(hint, mem);
    }

    pub fn mov_reg_mem(&mut self, dest: Reg, mem: Mem) {
        self.rex(dest.code(), mem.index_code(), mem.base.code());
        self.byte(0x8B);
        self.memory(dest.code(), mem);
    }

    pub fn mov_mem_reg(&mut self, mem: Mem, source: Reg) {
        self.rex(source.code(), mem.index_code(), mem.base.code());
        self.byte(0x89);
        self.memory(source.code(), mem);
    }

    pub fn mov_mem_imm32(&mut self, mem: Mem, value: i32) {
        self.rex(0, mem.index_code(), mem.base.code());
        self.byte(0xC7);
        self.memory(0, mem);
        self.imm32(value);
    }

    pub fn mov_mem_reg8(&mut self, mem: Mem, source: Reg) {
        self.rex_byte_full(source.code(), mem.index_code(), mem.base.code());
        self.byte(0x88);
        self.memory(source.code(), mem);
    }

    pub fn mov_mem_imm8(&mut self, mem: Mem, value: i8) {
        self.rex_byte_full(0, mem.index_code(), mem.base.code());
        self.byte(0xC6);
        self.memory(0, mem);
        self.byte(value.cast_unsigned());
    }

    pub fn movzx8_mem(&mut self, dest: Reg, mem: Mem) {
        self.rex(dest.code(), mem.index_code(), mem.base.code());
        self.byte(0x0F);
        self.byte(0xB6);
        self.memory(dest.code(), mem);
    }

    pub(super) fn rex_opt(&mut self, wide: bool, r: usize, x: usize, b: usize) {
        let prefix = 0x40
            | (u8::from(wide) << 3)
            | (u8::from(r >= 8) << 2)
            | (u8::from(x >= 8) << 1)
            | u8::from(b >= 8);
        if prefix != 0x40 {
            self.byte(prefix);
        }
    }

    pub fn mov32_mem(&mut self, dest: Reg, mem: Mem) {
        self.rex_opt(false, dest.code(), mem.index_code(), mem.base.code());
        self.byte(0x8B);
        self.memory(dest.code(), mem);
    }

    pub fn movsx8_mem(&mut self, dest: Reg, mem: Mem) {
        self.rex(dest.code(), mem.index_code(), mem.base.code());
        self.byte(0x0F);
        self.byte(0xBE);
        self.memory(dest.code(), mem);
    }

    pub fn movsx16_mem(&mut self, dest: Reg, mem: Mem) {
        self.rex(dest.code(), mem.index_code(), mem.base.code());
        self.byte(0x0F);
        self.byte(0xBF);
        self.memory(dest.code(), mem);
    }

    pub fn movzx16_mem(&mut self, dest: Reg, mem: Mem) {
        self.rex(dest.code(), mem.index_code(), mem.base.code());
        self.byte(0x0F);
        self.byte(0xB7);
        self.memory(dest.code(), mem);
    }

    pub fn movsxd_mem(&mut self, dest: Reg, mem: Mem) {
        self.rex(dest.code(), mem.index_code(), mem.base.code());
        self.byte(0x63);
        self.memory(dest.code(), mem);
    }

    pub fn movsxd_reg(&mut self, dest: Reg, source: Reg) {
        self.rex(dest.code(), 0, source.code());
        self.byte(0x63);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn mov_mem_reg16(&mut self, mem: Mem, source: Reg) {
        self.byte(0x66);
        self.rex_opt(false, source.code(), mem.index_code(), mem.base.code());
        self.byte(0x89);
        self.memory(source.code(), mem);
    }

    pub fn mov_mem_reg32(&mut self, mem: Mem, source: Reg) {
        self.rex_opt(false, source.code(), mem.index_code(), mem.base.code());
        self.byte(0x89);
        self.memory(source.code(), mem);
    }

    pub fn bswap32(&mut self, reg: Reg) {
        if reg.high() {
            self.byte(0x41);
        }
        self.byte(0x0F);
        self.byte(0xC8 | low3(reg.code()));
    }

    pub fn bswap64(&mut self, reg: Reg) {
        self.rex(0, 0, reg.code());
        self.byte(0x0F);
        self.byte(0xC8 | low3(reg.code()));
    }

    pub fn rol16_8(&mut self, reg: Reg) {
        self.byte(0x66);
        if reg.high() {
            self.byte(0x41);
        }
        self.byte(0xC1);
        self.modrm(3, 0, reg.code());
        self.byte(0x08);
    }

    pub fn lea(&mut self, dest: Reg, mem: Mem) {
        self.rex(dest.code(), mem.index_code(), mem.base.code());
        self.byte(0x8D);
        self.memory(dest.code(), mem);
    }

    pub fn lea32(&mut self, dest: Reg, mem: Mem) {
        self.rex_opt(false, dest.code(), mem.index_code(), mem.base.code());
        self.byte(0x8D);
        self.memory(dest.code(), mem);
    }

    pub fn cmp_mem_imm32(&mut self, mem: Mem, value: i32) {
        self.rex_opt(false, 0, mem.index_code(), mem.base.code());
        self.byte(0x81);
        self.memory(7, mem);
        self.imm32(value);
    }
}
