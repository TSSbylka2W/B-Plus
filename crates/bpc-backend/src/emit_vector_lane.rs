use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{Mem, Reg};

pub fn lane_mem(base: Reg, offset: u64) -> Result<Mem, BackendError> {
    let offset =
        i32::try_from(offset).map_err(|_| BackendError::new("vector lane offset overflow"))?;
    Ok(Mem::new(base, offset))
}

impl Emitter<'_> {
    pub(super) fn load_lane_bits(&mut self, dest: Reg, mem: Mem, width: u64, signed: bool) {
        match (width, signed) {
            (1, true) => self.asm.movsx8_mem(dest, mem),
            (1, false) => self.asm.movzx8_mem(dest, mem),
            (2, true) => self.asm.movsx16_mem(dest, mem),
            (2, false) => self.asm.movzx16_mem(dest, mem),
            (4, true) => self.asm.movsxd_mem(dest, mem),
            (4, false) => self.asm.mov32_mem(dest, mem),
            _ => self.asm.mov_reg_mem(dest, mem),
        }
    }

    pub(super) fn store_lane_bits(&mut self, mem: Mem, source: Reg, width: u64) {
        match width {
            1 => self.asm.mov_mem_reg8(mem, source),
            2 => self.asm.mov_mem_reg16(mem, source),
            4 => self.asm.mov_mem_reg32(mem, source),
            _ => self.asm.mov_mem_reg(mem, source),
        }
    }
}
