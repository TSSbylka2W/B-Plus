use crate::error::BackendError;
use crate::ptx::uni::Uni;
use bpc_mir::MirVReg;

impl Uni<'_> {
    pub(crate) fn emit_call(
        &mut self,
        dest: Option<MirVReg>,
        callee: MirVReg,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let Some(kind) = self.builtin_of(callee) else {
            return Err(BackendError::new(format!(
                "kernel `{}`: unresolved device call in PTX backend",
                self.function.name
            )));
        };
        self.emit_builtin(kind, dest, args)
    }

    pub(crate) fn arg(&self, args: &[MirVReg], index: usize) -> Result<String, BackendError> {
        args.get(index)
            .map(|arg| self.reg_of(*arg))
            .ok_or_else(|| BackendError::new("GPU intrinsic argument missing"))
    }

    pub(crate) fn dest_reg(&self, dest: Option<MirVReg>) -> Result<String, BackendError> {
        dest.map(|value| self.reg_of(value))
            .ok_or_else(|| BackendError::new("GPU intrinsic result expected"))
    }
}
