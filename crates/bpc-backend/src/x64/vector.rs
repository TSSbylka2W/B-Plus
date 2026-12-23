use super::asm::Assembler;
use super::reg::{Mem, Reg};
use super::sse::Xmm;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VectorOp {
    Add,
    Subtract,
    Xor,
    And,
    Or,
    SaturatingAdd,
    SaturatingSubtract,
    FloatAdd,
    FloatSubtract,
    FloatMultiply,
    FloatDivide,
}

impl VectorOp {
    pub fn sse_opcode(self, element_bytes: u8) -> u8 {
        match self {
            Self::Add => match element_bytes {
                1 => 0xFC,
                2 => 0xFD,
                4 => 0xFE,
                _ => 0xD4,
            },
            Self::Subtract => match element_bytes {
                1 => 0xF8,
                2 => 0xF9,
                4 => 0xFA,
                _ => 0xFB,
            },
            Self::Xor => 0xEF,
            Self::And => 0xDB,
            Self::Or => 0xEB,
            Self::SaturatingAdd => 0xDC,
            Self::SaturatingSubtract => 0xD8,
            Self::FloatAdd => 0x58,
            Self::FloatSubtract => 0x5C,
            Self::FloatMultiply => 0x59,
            Self::FloatDivide => 0x5E,
        }
    }

    pub fn sse_prefix_66(self, element_bytes: u8) -> bool {
        match self {
            Self::FloatAdd | Self::FloatSubtract | Self::FloatMultiply | Self::FloatDivide => {
                element_bytes == 8
            }
            _ => true,
        }
    }

    pub fn vex_pp(self, element_bytes: u8) -> u8 {
        u8::from(self.sse_prefix_66(element_bytes))
    }
}

impl Assembler {
    pub fn vector_sse_mem(&mut self, op: VectorOp, element_bytes: u8, dest: Xmm, mem: Mem) {
        if op.sse_prefix_66(element_bytes) {
            self.byte(0x66);
        }
        let rex = 0x40
            | (u8::from(dest.code() >= 8) << 2)
            | (u8::from(mem.index_code() >= 8) << 1)
            | u8::from(mem.base.code() >= 8);
        if rex != 0x40 {
            self.byte(rex);
        }
        self.byte(0x0F);
        self.byte(op.sse_opcode(element_bytes));
        self.memory(dest.code(), mem);
    }

    pub fn vector_sse_reg(&mut self, op: VectorOp, element_bytes: u8, dest: Xmm, source: Xmm) {
        if op.sse_prefix_66(element_bytes) {
            self.byte(0x66);
        }
        let rex = 0x40 | (u8::from(dest.code() >= 8) << 2) | u8::from(source.code() >= 8);
        if rex != 0x40 {
            self.byte(rex);
        }
        self.byte(0x0F);
        self.byte(op.sse_opcode(element_bytes));
        self.modrm(3, dest.code(), source.code());
    }

    pub fn movdqu_mem_xmm(&mut self, mem: Mem, source: Xmm) {
        self.byte(0xF3);
        let rex = 0x40
            | (u8::from(source.code() >= 8) << 2)
            | (u8::from(mem.index_code() >= 8) << 1)
            | u8::from(mem.base.code() >= 8);
        if rex != 0x40 {
            self.byte(rex);
        }
        self.byte(0x0F);
        self.byte(0x7F);
        self.memory(source.code(), mem);
    }

    pub fn avx_movdqu_load(&mut self, dest: Xmm, mem: Mem) {
        self.vex(mem, dest.code(), 0, 2, 0x6F);
    }

    pub fn avx_movdqu_store(&mut self, mem: Mem, source: Xmm) {
        self.vex(mem, source.code(), 0, 2, 0x7F);
    }

    pub fn avx_vector_mem(
        &mut self,
        op: VectorOp,
        element_bytes: u8,
        dest: Xmm,
        first: Xmm,
        mem: Mem,
    ) {
        self.vex(
            mem,
            dest.code(),
            first.code(),
            op.vex_pp(element_bytes),
            op.sse_opcode(element_bytes),
        );
    }

    pub fn pcmpeqb_xmm_reg(&mut self, dest: Xmm, source: Xmm) {
        self.sse_66_reg(0x74, dest, source);
    }

    pub fn pcmpeqd_xmm_reg(&mut self, dest: Xmm, source: Xmm) {
        self.sse_66_reg(0x76, dest, source);
    }

    pub fn avx_pcmpeqb_mem(&mut self, dest: Xmm, first: Xmm, mem: Mem) {
        self.vex(mem, dest.code(), first.code(), 1, 0x74);
    }

    pub fn avx_pcmpeqd_reg(&mut self, dest: Xmm, first: Xmm, second: Xmm) {
        self.vex_reg(dest, first, second, 1, 0x76);
    }

    pub fn avx_vpmovmskb_gp(&mut self, dest: Reg, source: Xmm) {
        self.byte(0xC5);
        self.byte(if dest.high() { 0x7D } else { 0xFD });
        self.byte(0xD7);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn avx_vptest_reg(&mut self, first: Xmm, second: Xmm) {
        self.vex_38_reg(first, Xmm::X0, second, 0x17);
    }

    pub fn avx_vpshufb_reg(&mut self, dest: Xmm, data: Xmm, mask: Xmm) {
        self.vex_38_reg(dest, data, mask, 0x00);
    }

    pub fn avx_pcmpeqb_reg(&mut self, dest: Xmm, first: Xmm, second: Xmm) {
        self.vex_reg(dest, first, second, 1, 0x74);
    }

    pub fn avx_vpsadbw_reg(&mut self, dest: Xmm, first: Xmm, second: Xmm) {
        self.vex_reg(dest, first, second, 1, 0xF6);
    }

    pub fn avx_vpbroadcastb_reg(&mut self, dest: Xmm, source: Xmm) {
        self.vex_38_reg(dest, Xmm::X0, source, 0x78);
    }

    pub fn avx_movdqa_reg(&mut self, dest: Xmm, source: Xmm) {
        self.vex_reg(dest, Xmm::X0, source, 1, 0x6F);
    }

    pub fn movdqa_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.sse_66_reg(0x6F, dest, source);
    }

    pub fn avx_vpmaxsd_reg(&mut self, dest: Xmm, first: Xmm, second: Xmm) {
        self.vex_38_reg(dest, first, second, 0x3D);
    }

    pub fn avx_vpmaxsd_mem(&mut self, dest: Xmm, first: Xmm, mem: Mem) {
        self.vex_38_mem(dest, first, mem, 0x3D);
    }

    pub fn pmaxsd_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.byte(0x66);
        let rex = 0x40 | (u8::from(dest.code() >= 8) << 2) | u8::from(source.code() >= 8);
        if rex != 0x40 {
            self.byte(rex);
        }
        self.byte(0x0F);
        self.byte(0x38);
        self.byte(0x3D);
        self.modrm(3, dest.code(), source.code());
    }

    fn vex_38_mem(&mut self, dest: Xmm, vvvv: Xmm, mem: Mem, opcode: u8) {
        let r = u8::from(dest.code() >= 8);
        let x = u8::from(mem.index_code() >= 8);
        let b = u8::from(mem.base.code() >= 8);
        let byte1 = ((r ^ 1) << 7) | ((x ^ 1) << 6) | ((b ^ 1) << 5) | 0x02;
        let inverted = u8::try_from((!vvvv.code()) & 0x0F).unwrap_or(0);
        let byte2 = (inverted << 3) | 0x05;
        self.byte(0xC4);
        self.byte(byte1);
        self.byte(byte2);
        self.byte(opcode);
        self.memory(dest.code(), mem);
    }

    pub fn avx_vextracti128_high(&mut self, dest: Xmm, source: Xmm) {
        self.byte(0xC4);
        self.byte(0xE3);
        self.byte(0x7D);
        self.byte(0x39);
        self.modrm(3, source.code(), dest.code());
        self.byte(1);
    }

    fn vex_38_reg(&mut self, dest: Xmm, vvvv: Xmm, second: Xmm, opcode: u8) {
        let inverted = u8::try_from((!vvvv.code()) & 0x0F).unwrap_or(0);
        self.byte(0xC4);
        self.byte(0xE2);
        self.byte((inverted << 3) | 0x05);
        self.byte(opcode);
        self.modrm(3, dest.code(), second.code());
    }

    fn sse_66_reg(&mut self, opcode: u8, dest: Xmm, source: Xmm) {
        self.byte(0x66);
        let rex = 0x40 | (u8::from(dest.code() >= 8) << 2) | u8::from(source.code() >= 8);
        if rex != 0x40 {
            self.byte(rex);
        }
        self.byte(0x0F);
        self.byte(opcode);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn avx_vector_reg(
        &mut self,
        op: VectorOp,
        element_bytes: u8,
        dest: Xmm,
        first: Xmm,
        second: Xmm,
    ) {
        self.vex_reg(
            dest,
            first,
            second,
            op.vex_pp(element_bytes),
            op.sse_opcode(element_bytes),
        );
    }

    fn vex_reg(&mut self, dest: Xmm, first: Xmm, second: Xmm, pp: u8, opcode: u8) {
        let byte1 = 0xE1;
        let inverted = u8::try_from((!first.code()) & 0x0F).unwrap_or(0);
        let byte2 = (inverted << 3) | 0x04 | (pp & 0x03);
        self.byte(0xC4);
        self.byte(byte1);
        self.byte(byte2);
        self.byte(opcode);
        self.modrm(3, dest.code(), second.code());
    }

    fn vex(&mut self, mem: Mem, reg: usize, vvvv: usize, pp: u8, opcode: u8) {
        let r = u8::from(reg >= 8);
        let x = u8::from(mem.index_code() >= 8);
        let b = u8::from(mem.base.code() >= 8);
        let byte1 = ((r ^ 1) << 7) | ((x ^ 1) << 6) | ((b ^ 1) << 5) | 0x01;
        let inverted = u8::try_from((!vvvv) & 0x0F).unwrap_or(0);
        let byte2 = (inverted << 3) | 0x04 | (pp & 0x03);
        self.byte(0xC4);
        self.byte(byte1);
        self.byte(byte2);
        self.byte(opcode);
        self.memory(reg, mem);
    }
}
