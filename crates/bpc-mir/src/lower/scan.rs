use super::Lowerer;
use crate::ir::MirInstr;
use bpc_bir::RegId;
use bpc_hir::{BuiltinFunction, FunctionId, HirFunctionKind};

impl Lowerer<'_> {
    pub(super) fn is_scan_function(&self, function: FunctionId) -> bool {
        matches!(
            self.hir.functions.get(function.index()).map(|f| &f.kind),
            Some(HirFunctionKind::Builtin(
                BuiltinFunction::ScanEq | BuiltinFunction::ShuffleLut
            ))
        )
    }

    pub(super) fn scan_builtin_of(&self, callee: RegId) -> Option<FunctionId> {
        let function = *self.function_refs.get(&callee)?;
        self.is_scan_function(function).then_some(function)
    }

    pub(super) fn lower_scan_builtin(
        &mut self,
        function: FunctionId,
        dest: RegId,
        args: &[RegId],
    ) -> bool {
        let Some(kind) = self.hir.functions.get(function.index()).map(|f| &f.kind) else {
            return false;
        };
        if args.len() != 2 {
            return false;
        }
        let ty = self.reg_type(args[0]);
        match kind {
            HirFunctionKind::Builtin(BuiltinFunction::ScanEq) => {
                let source = self.storage_address(self.storage(args[0]));
                let byte = self.reg_vreg(args[1]);
                self.emit_into(dest, |lower, dest| {
                    lower.emit(MirInstr::ScanEq {
                        dest,
                        source,
                        byte,
                        ty,
                    });
                });
                true
            }
            HirFunctionKind::Builtin(BuiltinFunction::ShuffleLut) => {
                let data = self.storage_address(self.storage(args[0]));
                let table = self.storage_address(self.storage(args[1]));
                let dest = self.storage_address(self.storage(dest));
                self.emit(MirInstr::ShuffleLut {
                    dest,
                    data,
                    table,
                    ty,
                });
                true
            }
            _ => false,
        }
    }
}
