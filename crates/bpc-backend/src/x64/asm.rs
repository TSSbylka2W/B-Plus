use super::reg::{Mem, Reg};

pub struct Code {
    pub bytes: Vec<u8>,
    pub labels: Vec<usize>,
    pub abs64: Vec<(usize, usize)>,
    pub abs32: Vec<(usize, usize)>,
}

#[derive(Default)]
pub struct Assembler {
    pub(super) bytes: Vec<u8>,
    pub(super) labels: Vec<Option<usize>>,
    pub(super) rel32: Vec<(usize, usize)>,
    pub(super) abs64: Vec<(usize, usize)>,
    pub(super) abs32: Vec<(usize, usize)>,
}

fn low3(value: usize) -> u8 {
    u8::try_from(value & 7).unwrap_or_default()
}

impl Assembler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn label(&mut self) -> usize {
        let id = self.labels.len();
        self.labels.push(None);
        id
    }

    pub fn bind(&mut self, label: usize) {
        if let Some(slot) = self.labels.get_mut(label) {
            *slot = Some(self.bytes.len());
        }
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn data(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    pub(super) fn byte(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub(super) fn imm32(&mut self, value: i32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub(super) fn rex(&mut self, r: usize, x: usize, b: usize) {
        self.byte(0x48 | (u8::from(r >= 8) << 2) | (u8::from(x >= 8) << 1) | u8::from(b >= 8));
    }

    pub(super) fn rex_byte(&mut self, r: usize, b: usize) {
        self.byte(0x40 | (u8::from(r >= 8) << 2) | u8::from(b >= 8));
    }

    pub(super) fn rex_byte_full(&mut self, r: usize, x: usize, b: usize) {
        self.byte(0x40 | (u8::from(r >= 8) << 2) | (u8::from(x >= 8) << 1) | u8::from(b >= 8));
    }

    pub(super) fn modrm(&mut self, mode: u8, reg: usize, rm: usize) {
        self.byte((mode << 6) | (low3(reg) << 3) | low3(rm));
    }

    pub(super) fn memory(&mut self, reg: usize, mem: Mem) {
        let base = mem.base.code();
        if let Some(index) = mem.index {
            self.modrm(2, reg, 4);
            self.byte((low3(index.code()) << 3) | low3(base));
        } else if base & 7 == 4 {
            self.modrm(2, reg, 4);
            self.byte(0x20 | low3(base));
        } else {
            self.modrm(2, reg, base);
        }
        self.imm32(mem.disp);
    }

    pub fn mov_imm64(&mut self, dest: Reg, value: u64) {
        if let Ok(short) = u32::try_from(value) {
            self.rex_opt(false, 0, 0, dest.code());
            self.byte(0xB8 | low3(dest.code()));
            self.imm32(short.cast_signed());
            return;
        }
        let signed = value.cast_signed();
        if let Ok(short) = i32::try_from(signed) {
            self.rex_opt(true, 0, 0, dest.code());
            self.byte(0xC7);
            self.modrm(3, 0, dest.code());
            self.imm32(short);
            return;
        }
        self.rex(0, 0, dest.code());
        self.byte(0xB8 | low3(dest.code()));
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn mov_imm_label(&mut self, dest: Reg, label: usize) {
        self.rex(0, 0, dest.code());
        self.byte(0xB8 | low3(dest.code()));
        let position = self.bytes.len();
        self.bytes.extend_from_slice(&0_u64.to_le_bytes());
        self.abs64.push((position, label));
    }

    pub fn mov_reg(&mut self, dest: Reg, source: Reg) {
        self.rex(source.code(), 0, dest.code());
        self.byte(0x89);
        self.modrm(3, source.code(), dest.code());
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

    pub fn zero_reg(&mut self, reg: Reg) {
        self.rex_opt(false, reg.code(), 0, reg.code());
        self.byte(0x31);
        self.modrm(3, reg.code(), reg.code());
    }

    pub fn lea_rip(&mut self, dest: Reg, label: usize) {
        self.rex(dest.code(), 0, 0);
        self.byte(0x8D);
        self.modrm(0, dest.code(), 5);
        self.rel32.push((self.bytes.len(), label));
        self.imm32(0);
    }

    pub fn address32(&mut self, label: usize) {
        let position = self.bytes.len();
        self.bytes.extend_from_slice(&0_u32.to_le_bytes());
        self.abs32.push((position, label));
    }

    pub fn pointer64(&mut self, label: usize) {
        let position = self.bytes.len();
        self.bytes.extend_from_slice(&0_u64.to_le_bytes());
        self.abs64.push((position, label));
    }

    pub fn finish(mut self) -> Code {
        for (position, label) in std::mem::take(&mut self.rel32) {
            let target = self.labels.get(label).copied().flatten().unwrap_or(0);
            let base = position.saturating_add(4);
            let relative = i64::try_from(target).unwrap_or(0) - i64::try_from(base).unwrap_or(0);
            let relative = i32::try_from(relative).unwrap_or(0);
            if let Some(slot) = self.bytes.get_mut(position..position.saturating_add(4)) {
                slot.copy_from_slice(&relative.to_le_bytes());
            }
        }
        let labels = self.labels.iter().map(|label| label.unwrap_or(0)).collect();
        Code {
            bytes: self.bytes,
            labels,
            abs64: self.abs64,
            abs32: self.abs32,
        }
    }
}
