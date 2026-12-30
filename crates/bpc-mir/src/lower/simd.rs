use super::Lowerer;
use crate::ir::{MirInstr, VectorSimdKind};
use bpc_bir::RegId;
use bpc_hir::{BuiltinFunction, FunctionId, HirFunctionKind};

impl Lowerer<'_> {
    pub(super) fn is_simd_function(&self, function: FunctionId) -> bool {
        matches!(
            self.hir
                .functions
                .get(function.index())
                .map(|function| &function.kind),
            Some(HirFunctionKind::Builtin(
                BuiltinFunction::SimdMax
                    | BuiltinFunction::SimdCmpeq
                    | BuiltinFunction::SimdMovemask
                    | BuiltinFunction::SimdReduceMax
            ))
        )
    }

    pub(super) fn simd_builtin_of(&self, callee: RegId) -> Option<FunctionId> {
        let function = *self.function_refs.get(&callee)?;
        self.is_simd_function(function).then_some(function)
    }

    pub(super) fn lower_simd_builtin(
        &mut self,
        function: FunctionId,
        dest: RegId,
        args: &[RegId],
    ) -> bool {
        let Some(kind) = self
            .hir
            .functions
            .get(function.index())
            .map(|function| &function.kind)
        else {
            return false;
        };
        let (simd_kind, expected) = match kind {
            HirFunctionKind::Builtin(BuiltinFunction::SimdMax) => (VectorSimdKind::Max, 2_usize),
            HirFunctionKind::Builtin(BuiltinFunction::SimdCmpeq) => {
                (VectorSimdKind::Cmpeq, 2_usize)
            }
            HirFunctionKind::Builtin(BuiltinFunction::SimdMovemask) => {
                (VectorSimdKind::Movemask, 1_usize)
            }
            HirFunctionKind::Builtin(BuiltinFunction::SimdReduceMax) => {
                (VectorSimdKind::ReduceMax, 1_usize)
            }
            _ => return false,
        };
        if args.len() != expected {
            return false;
        }
        let ty = self.reg_type(args[0]);
        if !ty.is_vector() {
            return false;
        }
        let left = self.storage_address(self.storage(args[0]));
        let right = if expected == 2 {
            self.storage_address(self.storage(args[1]))
        } else {
            left
        };
        match simd_kind {
            VectorSimdKind::Movemask | VectorSimdKind::ReduceMax => {
                self.emit_into(dest, |lower, dest| {
                    lower.emit(MirInstr::VectorSimd {
                        dest,
                        kind: simd_kind,
                        left,
                        right,
                        ty,
                    });
                });
            }
            _ => {
                let dest = self.storage_address(self.storage(dest));
                self.emit(MirInstr::VectorSimd {
                    dest,
                    kind: simd_kind,
                    left,
                    right,
                    ty,
                });
            }
        }
        true
    }
}
