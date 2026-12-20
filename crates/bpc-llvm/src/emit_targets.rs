use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use crate::runtime::{runtime_name, runtime_param_types, runtime_return_type, supported};
use crate::support::{I64, PTR, VOID};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::MirVReg;

impl FnEmitter<'_> {
    pub fn emit_user_call(
        &mut self,
        dest: Option<MirVReg>,
        target: FunctionId,
        args: &[MirVReg],
        sret: Option<MirVReg>,
    ) -> Result<(), LlvmError> {
        let signature = self
            .module
            .signature(target)
            .cloned()
            .ok_or_else(|| LlvmError::new("unknown function reference"))?;
        let cc = if self.module.is_fast(target) {
            "fastcc "
        } else {
            ""
        };
        let expected = args.len() + usize::from(signature.sret);
        if expected != signature.params.len() {
            return Err(LlvmError::new(format!(
                "function `{}` expects {} arguments, got {}",
                signature.name.trim_start_matches('@'),
                signature.params.len(),
                expected
            )));
        }
        let mut values = Vec::with_capacity(signature.params.len());
        for (index, arg) in args.iter().enumerate() {
            let param_type = signature.params.get(index).copied().unwrap_or(I64);
            let raw = self.load_reg(*arg);
            let source = self.vtype(*arg);
            let value = self.coerce(raw, source, param_type);
            values.push(format!("{param_type} {value}"));
        }
        if signature.sret {
            let pointer_reg =
                sret.ok_or_else(|| LlvmError::new("aggregate call is missing its sret pointer"))?;
            let pointer = self.load_ptr(pointer_reg);
            values.push(format!("ptr {pointer}"));
        } else if sret.is_some() {
            return Err(LlvmError::new(
                "non-aggregate call received an sret pointer",
            ));
        }
        let arguments = values.join(", ");
        let range_meta = if dest.is_some() && signature.ret == I64 {
            signature
                .return_range
                .and_then(|(lo, hi)| self.module.range_node_bounds(lo, hi))
                .map_or_else(String::new, |node| format!(", !range !{node}"))
        } else {
            String::new()
        };
        if signature.ret == VOID {
            self.push(format!("  call {cc}void {}({arguments})", signature.name));
            if let Some(dest) = dest {
                self.store_reg_typed(dest, "0".to_owned(), I64);
            }
            return Ok(());
        }
        let result = self.fresh();
        let noalias = if signature.noalias_return {
            "noalias "
        } else {
            ""
        };
        self.push(format!(
            "  {result} = call {cc}{noalias}{} {}({arguments}){range_meta}",
            signature.ret, signature.name
        ));
        self.assume_return_range(&result, signature.ret, signature.return_range);
        if let Some(dest) = dest {
            self.store_reg_typed(dest, result, signature.ret);
        }
        Ok(())
    }

    pub fn emit_builtin_call(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
        kind: BuiltinFunction,
    ) -> Result<(), LlvmError> {
        if !supported(kind) {
            return Err(LlvmError::new(format!(
                "LLVM backend does not support builtin `{}`",
                kind.name()
            )));
        }
        let param_types = runtime_param_types(kind);
        if args.len() != param_types.len() {
            return Err(LlvmError::new(format!(
                "builtin `{}` expects {} arguments, got {}",
                kind.name(),
                param_types.len(),
                args.len()
            )));
        }
        self.module.mark_runtime(kind);
        let mut values = Vec::with_capacity(args.len());
        for (arg, param_type) in args.iter().zip(param_types.iter().copied()) {
            let value = if param_type == PTR {
                self.load_ptr(*arg)
            } else {
                self.load_i64(*arg)
            };
            values.push(format!("{param_type} {value}"));
        }
        let arguments = values.join(", ");
        let return_type = runtime_return_type(kind);
        let name = runtime_name(kind);
        let cc = if self.module.runtime_is_fast(kind) {
            "fastcc "
        } else {
            ""
        };
        let noalias = if return_type == PTR { "noalias " } else { "" };
        let aligned = if crate::runtime::builtin_returns_ptr(kind) {
            "align 64 "
        } else {
            ""
        };
        if let Some(dest) = dest {
            if return_type == VOID {
                self.push(format!("  call {cc}void {name}({arguments})"));
                self.store_reg_typed(dest, "0".to_owned(), I64);
            } else {
                let result = self.fresh();
                self.push(format!(
                    "  {result} = call {cc}{aligned}{noalias}{return_type} {name}({arguments})"
                ));
                if crate::runtime::builtin_returns_ptr(kind) {
                    self.assume_aligned(&result, 64);
                }
                self.store_reg_typed(dest, result, return_type);
            }
        } else {
            self.push(format!(
                "  call {cc}{aligned}{noalias}{return_type} {name}({arguments})"
            ));
        }
        Ok(())
    }
}
