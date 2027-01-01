use super::{FnEmitter, LlvmError, PTR, VOID, runtime_name, supported};
impl FnEmitter<'_> {
    pub(crate) fn emit_func_addr(
        &mut self,
        dest: bpc_mir::MirVReg,
        function: bpc_hir::FunctionId,
    ) -> Result<(), LlvmError> {
        let symbol = if let Some(kind) = self.module.builtin(function) {
            if !supported(kind) {
                return Err(LlvmError::new(format!(
                    "LLVM backend does not support builtin `{}`",
                    kind.name()
                )));
            }
            if kind.is_system() {
                crate::emit_system::require(self.module, kind);
            } else {
                self.module.mark_runtime(kind);
            }
            runtime_name(kind)
        } else if self.module.signature(function).is_some() {
            crate::context::function_name(function)
        } else {
            return Err(LlvmError::new("unknown function reference"));
        };
        let pointer = if self.vtype(dest) == PTR {
            symbol
        } else {
            let integer = self.fresh();
            self.push(format!("  {integer} = ptrtoint ptr {symbol} to i64"));
            let ty = self.vtype(dest);
            self.coerce(integer, crate::support::I64, ty)
        };
        if self.vtype(dest) == VOID {
            return Ok(());
        }
        self.store_reg(dest, &pointer);
        Ok(())
    }
}
