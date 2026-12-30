use super::asm::Assembler;
use super::reg::Reg;
use super::sse::Xmm;

impl Assembler {
    pub fn pslld_xmm(&mut self, dest: Xmm, count: u8) {
        self.byte(0x66);
        self.byte(0x0F);
        self.byte(0x72);
        self.modrm(3, 6, dest.code());
        self.byte(count);
    }

    pub fn psllq_xmm(&mut self, dest: Xmm, count: u8) {
        self.byte(0x66);
        self.byte(0x0F);
        self.byte(0x73);
        self.modrm(3, 6, dest.code());
        self.byte(count);
    }

    pub fn avx_pslld_imm(&mut self, dest: Xmm, count: u8) {
        self.avx_shift_imm(dest, 0x72, count);
    }

    pub fn avx_psllq_imm(&mut self, dest: Xmm, count: u8) {
        self.avx_shift_imm(dest, 0x73, count);
    }

    pub fn avx_psrld_imm(&mut self, dest: Xmm, count: u8) {
        self.avx_shift_group(dest, 0x72, 2, count);
    }

    pub fn psrld_xmm(&mut self, dest: Xmm, count: u8) {
        self.byte(0x66);
        self.byte(0x0F);
        self.byte(0x72);
        self.modrm(3, 2, dest.code());
        self.byte(count);
    }

    fn avx_shift_imm(&mut self, dest: Xmm, opcode: u8, count: u8) {
        self.avx_shift_group(dest, opcode, 6, count);
    }

    fn avx_shift_group(&mut self, dest: Xmm, opcode: u8, group: usize, count: u8) {
        let inverted = u8::try_from((!dest.code()) & 0x0F).unwrap_or(0);
        self.byte(0xC4);
        self.byte(0xE1);
        self.byte((inverted << 3) | 0x05);
        self.byte(opcode);
        self.modrm(3, group, dest.code());
        self.byte(count);
    }

    pub fn maxss_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.byte(0xF3);
        self.byte(0x0F);
        self.byte(0x5F);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn maxsd_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.byte(0xF2);
        self.byte(0x0F);
        self.byte(0x5F);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn cmpps_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.byte(0x0F);
        self.byte(0xC2);
        self.modrm(3, dest.code(), source.code());
        self.byte(0x00);
    }

    pub fn cmppd_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.byte(0x66);
        self.byte(0x0F);
        self.byte(0xC2);
        self.modrm(3, dest.code(), source.code());
        self.byte(0x00);
    }

    pub fn movmskps_gp(&mut self, dest: Reg, source: Xmm) {
        self.byte(0x0F);
        self.byte(0x50);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn movmskpd_gp(&mut self, dest: Reg, source: Xmm) {
        self.byte(0x66);
        self.byte(0x0F);
        self.byte(0x50);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn avx_cmpps_reg(&mut self, dest: Xmm, first: Xmm, second: Xmm) {
        self.avx_float_compare(dest, first, second, 0);
    }

    pub fn avx_cmppd_reg(&mut self, dest: Xmm, first: Xmm, second: Xmm) {
        self.avx_float_compare(dest, first, second, 1);
    }

    fn avx_float_compare(&mut self, dest: Xmm, first: Xmm, second: Xmm, pp: u8) {
        let inverted = u8::try_from((!first.code()) & 0x0F).unwrap_or(0);
        self.byte(0xC4);
        self.byte(0xE1);
        self.byte((inverted << 3) | 0x04 | pp);
        self.byte(0xC2);
        self.modrm(3, dest.code(), second.code());
        self.byte(0x00);
    }

    pub fn avx_movmskps_gp(&mut self, dest: Reg, source: Xmm) {
        self.avx_movmsk(dest, source, 0);
    }

    pub fn avx_movmskpd_gp(&mut self, dest: Reg, source: Xmm) {
        self.avx_movmsk(dest, source, 1);
    }

    fn avx_movmsk(&mut self, dest: Reg, source: Xmm, pp: u8) {
        self.byte(0xC4);
        self.byte(0xE1);
        self.byte(0x7C | pp);
        self.byte(0x50);
        self.modrm(3, dest.code(), source.code());
    }
}
