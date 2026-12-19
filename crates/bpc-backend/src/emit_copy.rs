use crate::emit::Emitter;
use crate::error::BackendError;
use bpc_mir::MirVReg;

impl Emitter<'_> {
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
