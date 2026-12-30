use super::asm::Assembler;
use super::ops::FloatOp;
use super::reg::{Mem, Reg};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Xmm {
    X0 = 0,
    X1 = 1,
    X2 = 2,
    X3 = 3,
}

impl Xmm {
    pub const fn code(self) -> usize {
        self as usize
    }
}

impl Assembler {
    fn sse_prefix(&mut self, mandatory: u8, rex_w: bool, reg: usize, rm: usize) {
        self.byte(mandatory);
        if rex_w || reg >= 8 || rm >= 8 {
            self.byte(0x40 | (u8::from(rex_w) << 3) | u8::from(rm >= 8));
        }
    }

    pub fn movq_xmm(&mut self, xmm: Xmm, source: Reg) {
        self.sse_prefix(0x66, true, xmm.code(), source.code());
        self.byte(0x0F);
        self.byte(0x6E);
        self.modrm(3, xmm.code(), source.code());
    }

    pub fn movq_gp(&mut self, dest: Reg, xmm: Xmm) {
        self.sse_prefix(0x66, true, xmm.code(), dest.code());
        self.byte(0x0F);
        self.byte(0x7E);
        self.modrm(3, xmm.code(), dest.code());
    }

    pub fn alu_xmm(&mut self, op: FloatOp, dest: Xmm, source: Xmm) {
        let (prefix, opcode) = match op {
            FloatOp::Add => (0xF2, 0x58),
            FloatOp::Subtract => (0xF2, 0x5C),
            FloatOp::Multiply => (0xF2, 0x59),
            FloatOp::Divide => (0xF2, 0x5E),
            FloatOp::Compare => (0x66, 0x2E),
        };
        self.sse_prefix(prefix, false, dest.code(), source.code());
        self.byte(0x0F);
        self.byte(opcode);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn alu_xmm32(&mut self, op: FloatOp, dest: Xmm, source: Xmm) {
        let opcode = match op {
            FloatOp::Add => 0x58,
            FloatOp::Subtract => 0x5C,
            FloatOp::Multiply => 0x59,
            FloatOp::Divide => 0x5E,
            FloatOp::Compare => 0x2E,
        };
        self.sse_prefix(0xF3, false, dest.code(), source.code());
        self.byte(0x0F);
        self.byte(opcode);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn ucomiss_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.byte(0x0F);
        self.byte(0x2E);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn cvtsi2sd(&mut self, dest: Xmm, source: Reg) {
        self.sse_prefix(0xF2, true, dest.code(), source.code());
        self.byte(0x0F);
        self.byte(0x2A);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn cvtss2sd(&mut self, dest: Xmm, source: Xmm) {
        self.sse_prefix(0xF3, false, dest.code(), source.code());
        self.byte(0x0F);
        self.byte(0x5A);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn cvtsd2ss(&mut self, dest: Xmm, source: Xmm) {
        self.sse_prefix(0xF2, false, dest.code(), source.code());
        self.byte(0x0F);
        self.byte(0x5A);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn cvttsd2si(&mut self, dest: Reg, source: Xmm) {
        self.sse_prefix(0xF2, true, dest.code(), source.code());
        self.byte(0x0F);
        self.byte(0x2C);
        self.modrm(3, dest.code(), source.code());
    }

    fn sse_mem_prefix(&mut self, mandatory: u8, reg: usize, index: usize, base: Reg) {
        self.byte(mandatory);
        let rex = 0x40
            | (u8::from(reg >= 8) << 2)
            | (u8::from(index >= 8) << 1)
            | u8::from(base.code() >= 8);
        if rex != 0x40 {
            self.byte(rex);
        }
    }

    fn sse_both(&mut self, opcode: u8, dest: Xmm, source: Xmm) {
        self.sse_prefix(0x66, false, dest.code(), source.code());
        self.byte(0x0F);
        self.byte(opcode);
        self.modrm(3, dest.code(), source.code());
    }

    pub fn movdqu_xmm_mem(&mut self, dest: Xmm, mem: Mem) {
        self.sse_mem_prefix(0xF3, dest.code(), mem.index_code(), mem.base);
        self.byte(0x0F);
        self.byte(0x6F);
        self.memory(dest.code(), mem);
    }

    pub fn movdqu_xmm_rip(&mut self, dest: Xmm, label: usize) {
        self.sse_mem_prefix(0xF3, dest.code(), 0, Reg::Rax);
        self.byte(0x0F);
        self.byte(0x6F);
        self.modrm(0, dest.code(), 5);
        self.rel32.push((self.bytes.len(), label, 0));
        self.imm32(0);
    }

    pub fn pcmpeqb_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.sse_both(0x74, dest, source);
    }

    pub fn por_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.sse_both(0xEB, dest, source);
    }

    pub fn pxor_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.sse_both(0xEF, dest, source);
    }

    pub fn psadbw_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.sse_both(0xF6, dest, source);
    }

    pub fn psrldq_xmm(&mut self, dest: Xmm, count: u8) {
        self.byte(0x66);
        self.byte(0x0F);
        self.byte(0x73);
        self.modrm(3, 3, dest.code());
        self.byte(count);
    }

    pub fn punpcklqdq(&mut self, dest: Xmm, source: Xmm) {
        self.sse_both(0x6C, dest, source);
    }

    pub fn paddq_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.sse_both(0xD4, dest, source);
    }

    pub fn pshufb_xmm(&mut self, dest: Xmm, mask: Xmm) {
        self.sse_prefix(0x66, false, dest.code(), mask.code());
        self.byte(0x0F);
        self.byte(0x38);
        self.byte(0x00);
        self.modrm(3, dest.code(), mask.code());
    }

    pub fn punpcklbw_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.sse_both(0x60, dest, source);
    }

    pub fn punpcklwd_xmm(&mut self, dest: Xmm, source: Xmm) {
        self.sse_both(0x61, dest, source);
    }

    pub fn pshufd_xmm(&mut self, dest: Xmm, source: Xmm, selector: u8) {
        self.sse_prefix(0x66, false, dest.code(), source.code());
        self.byte(0x0F);
        self.byte(0x70);
        self.modrm(3, dest.code(), source.code());
        self.byte(selector);
    }

    pub fn pmovmskb_gp(&mut self, dest: Reg, source: Xmm) {
        self.byte(0x66);
        if dest.high() {
            self.byte(0x44);
        }
        self.byte(0x0F);
        self.byte(0xD7);
        self.modrm(3, dest.code(), source.code());
    }
}
