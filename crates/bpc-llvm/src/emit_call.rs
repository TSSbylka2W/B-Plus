use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use crate::support::{I64, VOID, call_scalar_type};
use bpc_hir::BuiltinFunction;
use bpc_mir::MirVReg;
use bpc_typecheck::Ty;

impl FnEmitter<'_> {
    pub fn emit_call(
        &mut self,
        block: usize,
        position: usize,
        dest: Option<MirVReg>,
        callee: MirVReg,
        args: &[MirVReg],
        sret: Option<MirVReg>,
    ) -> Result<(), LlvmError> {
        let target = self.analysis.callee.get(callee.index()).copied().flatten();
        if let Some(id) = target {
            if let Some(kind) = self.module.builtin(id) {
                if sret.is_some() {
                    return Err(LlvmError::new(format!(
                        "builtin `{}` cannot use an sret argument",
                        kind.name()
                    )));
                }
                if self.emit_inline_builtin(block, position, dest, args, kind) {
                    return Ok(());
                }
                return self.emit_builtin_call(dest, args, kind);
            }
            return self.emit_user_call(dest, id, args, sret);
        }
        self.emit_indirect_call(dest, callee, args, sret);
        Ok(())
    }

    fn emit_inline_builtin(
        &mut self,
        block: usize,
        position: usize,
        dest: Option<MirVReg>,
        args: &[MirVReg],
        kind: BuiltinFunction,
    ) -> bool {
        let Some(dest) = dest else {
            return false;
        };
        match kind {
            BuiltinFunction::MemReadI64
                if args.len() == 2 && self.nonneg(block, position, args[1]) =>
            {
                self.inline_read(dest, args[0], args[1], true);
                true
            }
            BuiltinFunction::MemReadU8
                if args.len() == 2 && self.nonneg(block, position, args[1]) =>
            {
                self.inline_read(dest, args[0], args[1], false);
                true
            }
            BuiltinFunction::MemWriteI64
                if args.len() == 3 && self.nonneg(block, position, args[1]) =>
            {
                self.inline_write(dest, args[0], args[1], args[2], true);
                true
            }
            BuiltinFunction::MemWriteU8
                if args.len() == 3 && self.nonneg(block, position, args[1]) =>
            {
                self.inline_write(dest, args[0], args[1], args[2], false);
                true
            }
            _ => false,
        }
    }

    fn inline_read(&mut self, dest: MirVReg, base: MirVReg, offset: MirVReg, wide: bool) {
        let base_value = self.load_ptr(base);
        let offset_value = self.load_i64(offset);
        let alias = self.alias_metadata(base);
        let address = self.fresh();
        self.push(format!(
            "  {address} = getelementptr inbounds i8, ptr {base_value}, i64 {offset_value}"
        ));
        let raw = self.fresh();
        if wide {
            self.push(format!("  {raw} = load i64, ptr {address}, align 1{alias}"));
            self.store_reg_typed(dest, raw, I64);
        } else {
            self.push(format!("  {raw} = load i8, ptr {address}, align 1{alias}"));
            let wide_value = self.fresh();
            self.push(format!("  {wide_value} = zext i8 {raw} to i64"));
            self.store_reg_typed(dest, wide_value, I64);
        }
    }

    fn inline_write(
        &mut self,
        dest: MirVReg,
        base: MirVReg,
        offset: MirVReg,
        value: MirVReg,
        wide: bool,
    ) {
        let base_value = self.load_ptr(base);
        let offset_value = self.load_i64(offset);
        let alias = self.alias_metadata(base);
        let address = self.fresh();
        self.push(format!(
            "  {address} = getelementptr inbounds i8, ptr {base_value}, i64 {offset_value}"
        ));
        let raw = self.load_i64(value);
        if wide {
            self.push(format!("  store i64 {raw}, ptr {address}, align 1{alias}"));
        } else {
            let narrowed = self.fresh();
            self.push(format!("  {narrowed} = trunc i64 {raw} to i8"));
            self.push(format!(
                "  store i8 {narrowed}, ptr {address}, align 1{alias}"
            ));
        }
        self.store_reg_typed(dest, "0".to_owned(), I64);
    }

    fn emit_indirect_call(
        &mut self,
        dest: Option<MirVReg>,
        callee: MirVReg,
        args: &[MirVReg],
        sret: Option<MirVReg>,
    ) {
        let function_type = self
            .function
            .vregs
            .get(callee.index())
            .map(|info| info.ty.clone());
        let (param_types, return_type) = if let Some(Ty::Fn { params, ret }) = function_type {
            let types: Vec<&'static str> = params.iter().map(call_scalar_type).collect();
            let result = if sret.is_some() {
                VOID
            } else {
                call_scalar_type(&ret)
            };
            (types, result)
        } else {
            let types: Vec<&'static str> = args.iter().map(|arg| self.vtype(*arg)).collect();
            let result = if sret.is_some() {
                VOID
            } else if let Some(dest) = dest {
                self.vtype(dest)
            } else {
                I64
            };
            (types, result)
        };
        let mut values = Vec::with_capacity(args.len() + usize::from(sret.is_some()));
        for (index, arg) in args.iter().enumerate() {
            let target = param_types
                .get(index)
                .copied()
                .unwrap_or_else(|| self.vtype(*arg));
            let raw = self.load_reg(*arg);
            let source = self.vtype(*arg);
            let value = self.coerce(raw, source, target);
            values.push(format!("{target} {value}"));
        }
        if let Some(sret) = sret {
            let pointer = self.load_ptr(sret);
            values.push(format!("ptr {pointer}"));
        }
        let callee_value = self.load_ptr(callee);
        let arguments = values.join(", ");
        if return_type == VOID {
            self.push(format!("  call void {callee_value}({arguments})"));
            if let Some(dest) = dest {
                self.store_reg_typed(dest, "0".to_owned(), I64);
            }
            return;
        }
        if let Some(dest) = dest {
            let result = self.fresh();
            self.push(format!(
                "  {result} = call {return_type} {callee_value}({arguments})"
            ));
            self.store_reg_typed(dest, result, return_type);
        } else {
            self.push(format!("  call {return_type} {callee_value}({arguments})"));
        }
    }
}
