use super::reg::{Mem, Reg};

const FUNCTION_ALIGNMENT: usize = 16;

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
    pub(super) rel32: Vec<(usize, usize, i32)>,
    pub(super) abs64: Vec<(usize, usize)>,
    pub(super) abs32: Vec<(usize, usize)>,
}

pub(super) fn low3(value: usize) -> u8 {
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

    pub fn align_code(&mut self) {
        let mask = FUNCTION_ALIGNMENT - 1;
        let padding = self.bytes.len().wrapping_neg() & mask;
        for _ in 0..padding {
            self.byte(0x90);
        }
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
        if let Some(label) = mem.rip {
            self.modrm(0, reg, 5);
            let position = self.bytes.len();
            self.rel32.push((position, label, mem.disp));
            self.imm32(0);
            return;
        }
        let base = mem.base.code();
        if let Some(index) = mem.index {
            self.modrm(2, reg, 4);
            let scale = match mem.scale {
                2 => 1,
                4 => 2,
                8 => 3,
                _ => 0,
            };
            self.byte((scale << 6) | (low3(index.code()) << 3) | low3(base));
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

    pub fn zero_reg(&mut self, reg: Reg) {
        self.rex_opt(false, reg.code(), 0, reg.code());
        self.byte(0x31);
        self.modrm(3, reg.code(), reg.code());
    }

    pub fn rep_stosb(&mut self) {
        self.byte(0xF3);
        self.byte(0xAA);
    }

    pub fn rdrand64(&mut self, dest: Reg) {
        self.rex_opt(true, 0, 0, dest.code());
        self.byte(0x0F);
        self.byte(0xC7);
        self.modrm(3, 6, dest.code());
    }

    pub fn lea_rip(&mut self, dest: Reg, label: usize) {
        self.rex(dest.code(), 0, 0);
        self.byte(0x8D);
        self.modrm(0, dest.code(), 5);
        self.rel32.push((self.bytes.len(), label, 0));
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
        for (position, label, addend) in std::mem::take(&mut self.rel32) {
            let target = self.labels.get(label).copied().flatten().unwrap_or(0);
            let base = position.saturating_add(4);
            let relative = i64::try_from(target).unwrap_or(0) - i64::try_from(base).unwrap_or(0)
                + i64::from(addend);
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

    pub fn vzeroupper(&mut self) {
        self.byte(0xC5);
        self.byte(0xF8);
        self.byte(0x77);
    }

    pub fn cpuid(&mut self) {
        self.byte(0x0F);
        self.byte(0xA2);
    }

    pub fn xgetbv(&mut self) {
        self.byte(0x0F);
        self.byte(0x01);
        self.byte(0xD0);
    }
}
