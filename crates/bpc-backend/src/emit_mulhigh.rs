use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::Reg;
use bpc_mir::MirVReg;

impl Emitter<'_> {
    pub(super) fn emit_mul_high(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        right: MirVReg,
    ) -> Result<(), BackendError> {
        let left_source = self.plain_alloc_source(left);
        let right_source = self.plain_alloc_source(right);
        let temp = match left_source {
            Some(reg @ (Reg::R10 | Reg::R11)) => reg,
            _ if right_source != Some(Reg::R10) => Reg::R10,
            _ => Reg::R11,
        };
        self.load_into(left, temp)?;
        self.load_into(right, Reg::Rcx)?;
        self.asm.mov_reg(Reg::Rax, temp);
        self.asm.mul(Reg::Rcx);
        self.store_from(dest, Reg::Rdx)
    }
}
