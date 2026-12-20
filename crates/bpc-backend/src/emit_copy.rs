use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{Cond, Reg};
use bpc_mir::MirVReg;

impl Emitter<'_> {
    pub(super) fn emit_select(
        &mut self,
        dest: MirVReg,
        condition: MirVReg,
        then_value: MirVReg,
        else_value: MirVReg,
    ) -> Result<(), BackendError> {
        self.load_into(condition, Reg::R10)?;
        self.asm.test(Reg::R10, Reg::R10);
        self.asm.setcc(Cond::NotEqual, Reg::R10);
        self.asm.movzx8(Reg::R10, Reg::R10);
        self.load_into(else_value, Reg::Rax)?;
        self.load_into(then_value, Reg::R11)?;
        self.asm.test(Reg::R10, Reg::R10);
        self.asm.cmov(Cond::NotEqual, Reg::Rax, Reg::R11);
        self.store(dest)
    }

    pub(super) fn emit_copy_value(
        &mut self,
        dest: MirVReg,
        source: MirVReg,
    ) -> Result<(), BackendError> {
        let known = self.known_const(source);
        self.set_const(dest, known);
        if let Some(dest_reg) = self.alloc_regs.get(dest.index()).copied().flatten() {
            return self.load_into(source, dest_reg);
        }
        if let Some(source_reg) = self.plain_alloc_source(source) {
            return self.store_from(dest, source_reg);
        }
        self.load(source)?;
        self.store(dest)
    }
}
