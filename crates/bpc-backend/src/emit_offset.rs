use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{AluOp, Mem, Reg, Shift};
use bpc_mir::MirVReg;

impl Emitter<'_> {
    pub(super) fn emit_offset(
        &mut self,
        dest: MirVReg,
        base: MirVReg,
        bytes: i64,
    ) -> Result<(), BackendError> {
        if let Some(dest_reg) = self.alloc_regs.get(dest.index()).copied().flatten() {
            if let Some(base_reg) = self.plain_alloc_source(base)
                && let Ok(displacement) = i32::try_from(bytes)
            {
                self.asm.lea(dest_reg, Mem::new(base_reg, displacement));
                return Ok(());
            }
            if let Some(value) = self.plain_const(base) {
                self.asm
                    .mov_imm64(dest_reg, value.wrapping_add(bytes).cast_unsigned());
                return Ok(());
            }
        }
        self.load(base)?;
        self.add_constant(bytes);
        self.store(dest)
    }

    pub(super) fn emit_index(
        &mut self,
        dest: MirVReg,
        base: MirVReg,
        index: MirVReg,
        scale: u32,
    ) -> Result<(), BackendError> {
        if let Some(dest_reg) = self.alloc_regs.get(dest.index()).copied().flatten()
            && let Some(base_reg) = self.plain_alloc_source(base)
            && let Some(index_reg) = self.plain_alloc_source(index)
            && matches!(scale, 1 | 2 | 4 | 8)
        {
            let scale_byte = u8::try_from(scale).unwrap_or(1);
            self.asm.lea(
                dest_reg,
                Mem::with_scaled_index(base_reg, index_reg, 0, scale_byte),
            );
            return Ok(());
        }
        if let Some(shift) = power_shift(scale)
            && let Some(dest_reg) = self.alloc_regs.get(dest.index()).copied().flatten()
            && let Some(base_reg) = self.plain_alloc_source(base)
            && let Some(index_reg) = self.plain_alloc_source(index)
        {
            self.asm.mov_reg(Reg::R10, index_reg);
            self.asm.shift_imm8(Shift::Left, Reg::R10, shift);
            self.asm
                .lea(dest_reg, Mem::with_index(base_reg, Reg::R10, 0));
            return Ok(());
        }
        self.load(base)?;
        self.load_into(index, Reg::Rcx)?;
        match scale {
            1 => self.asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx),
            2 | 4 | 8 => {
                let scale = u8::try_from(scale).unwrap_or(1);
                self.asm.lea(
                    Reg::Rax,
                    Mem::with_scaled_index(Reg::Rax, Reg::Rcx, 0, scale),
                );
            }
            _ => {
                if let Some(shift) = power_shift(scale) {
                    self.asm.shift_imm8(Shift::Left, Reg::Rcx, shift);
                } else {
                    self.asm.mov_imm64(Reg::R10, u64::from(scale));
                    self.asm.imul(Reg::Rcx, Reg::R10);
                }
                self.asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx);
            }
        }
        self.store(dest)
    }
}

fn power_shift(scale: u32) -> Option<u8> {
    if scale > 8 && scale.is_power_of_two() {
        u8::try_from(scale.trailing_zeros()).ok()
    } else {
        None
    }
}
