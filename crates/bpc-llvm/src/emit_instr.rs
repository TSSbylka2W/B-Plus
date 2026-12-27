use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use crate::runtime::{runtime_name, supported};
use crate::support::{PTR, VOID};
use bpc_mir::MirInstr;

impl FnEmitter<'_> {
    pub fn emit_instr(
        &mut self,
        block: usize,
        position: usize,
        instr: &MirInstr,
    ) -> Result<(), LlvmError> {
        self.begin_instr();
        if let Some(result) = self.emit_memory_instr(instr) {
            return result;
        }
        let outcome = match instr {
            MirInstr::Const { dest, value } => {
                let value = self.const_value(*dest, value)?;
                self.store_reg(*dest, &value);
                Ok(())
            }
            MirInstr::Copy { dest, source } => {
                let value = self.load_reg(*source);
                let from = self.vtype(*source);
                self.store_reg_typed(*dest, value, from);
                Ok(())
            }
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => self.emit_binary(block, position, *dest, *op, *left, *right),
            MirInstr::MulHigh { dest, left, right } => {
                self.emit_mul_high(*dest, *left, *right);
                Ok(())
            }
            MirInstr::Unary { dest, op, operand } => {
                self.emit_unary(*dest, *op, *operand);
                Ok(())
            }
            MirInstr::Cast {
                dest,
                operand,
                target,
            } => {
                self.emit_cast(*dest, *operand, target);
                Ok(())
            }
            MirInstr::VectorBinary {
                dest,
                op,
                left,
                right,
                ty,
            } => self.emit_vector_binary(*dest, *op, *left, *right, ty),
            MirInstr::VectorUnary {
                dest,
                op,
                operand,
                ty,
            } => self.emit_vector_unary(*dest, *op, *operand, ty),
            MirInstr::VectorCompare {
                dest,
                op,
                left,
                right,
                ty,
            } => self.emit_vector_compare(*dest, *op, *left, *right, ty),
            MirInstr::VectorSimd {
                dest,
                kind,
                left,
                right,
                ty,
            } => self.emit_vector_simd(*dest, *kind, *left, *right, ty),
            MirInstr::ScanEq {
                dest,
                source,
                byte,
                ty,
            } => self.emit_scan_eq(*dest, *source, *byte, ty),
            MirInstr::ShuffleLut {
                dest,
                data,
                table,
                ty,
            } => self.emit_shuffle_lut(*dest, *data, *table, ty),
            MirInstr::Select {
                dest,
                condition,
                then_value,
                else_value,
            } => {
                self.emit_select(*dest, *condition, *then_value, *else_value);
                Ok(())
            }
            MirInstr::FuncAddr { dest, function } => self.emit_func_addr(*dest, *function),
            MirInstr::Call {
                dest,
                callee,
                args,
                sret,
            } => self.emit_call(block, position, *dest, *callee, args, *sret),
            MirInstr::Opaque { name, .. } => Err(opaque_error(name)),
            _ => Ok(()),
        };
        outcome?;
        self.assume_dest_range(block, position, instr);
        Ok(())
    }

    fn assume_dest_range(&mut self, block: usize, position: usize, instr: &MirInstr) {
        if let Some(dest) = crate::analysis::dest_of(instr)
            && self.needs_range_assume(block, position, instr, dest)
        {
            self.assume_node_range(dest, block, position);
        }
    }

    pub fn instr_facts(&self, block: usize, position: usize) -> bpc_mir::InstrFacts {
        self.facts
            .get(block)
            .and_then(|row| row.get(position))
            .copied()
            .unwrap_or(bpc_mir::InstrFacts {
                nsw: false,
                nuw: false,
                range: None,
            })
    }

    fn emit_memory_instr(&mut self, instr: &MirInstr) -> Option<Result<(), LlvmError>> {
        let result = match instr {
            MirInstr::SlotAddr { dest, slot } => {
                if slot.index() >= self.function.slots.len() {
                    Err(LlvmError::new("unknown MIR slot"))
                } else {
                    let pointer = format!("%s{}", slot.index());
                    self.store_reg_typed(*dest, pointer, PTR);
                    Ok(())
                }
            }
            MirInstr::GlobalAddr { dest, global } => {
                if global.index() >= self.module.global_defs.len() {
                    Err(LlvmError::new("unknown global"))
                } else {
                    let pointer = format!("@bpc_g{}", global.index());
                    self.store_reg_typed(*dest, pointer, PTR);
                    Ok(())
                }
            }
            MirInstr::Offset { dest, base, bytes } => {
                let base_value = self.load_ptr(*base);
                let result = if *bytes == 0 {
                    base_value
                } else {
                    let temp = self.fresh();
                    self.push(format!(
                        "  {temp} = getelementptr inbounds i8, ptr {base_value}, i64 {bytes}"
                    ));
                    temp
                };
                self.store_reg_typed(*dest, result, PTR);
                Ok(())
            }
            MirInstr::Index {
                dest,
                base,
                index,
                scale,
            } => {
                let address = self.index_address(*base, *index, *scale);
                self.store_reg_typed(*dest, address, PTR);
                Ok(())
            }
            MirInstr::Load { dest, address, ty } => {
                self.emit_load_typed(*dest, *address, ty, true);
                Ok(())
            }
            MirInstr::Store { address, value, ty } => {
                self.emit_store_typed(*address, *value, ty);
                Ok(())
            }
            MirInstr::LoadBe {
                dest,
                address,
                kind,
            } => {
                let ty = bpc_typecheck::Ty::Int(*kind);
                self.emit_load_typed(*dest, *address, &ty, false);
                Ok(())
            }
            MirInstr::StoreBe {
                address,
                value,
                kind,
            } => {
                let ty = bpc_typecheck::Ty::Int(*kind);
                self.emit_store_typed(*address, *value, &ty);
                Ok(())
            }
            MirInstr::MemCopy {
                dest,
                source,
                bytes,
            } => {
                self.emit_mem_copy(*dest, *source, *bytes);
                Ok(())
            }
            MirInstr::Zero { address, bytes } => {
                self.emit_zero(*address, *bytes);
                Ok(())
            }
            MirInstr::BoundsCheck { index, length } => {
                self.emit_bounds_check(*index, *length);
                Ok(())
            }
            MirInstr::Prefetch { address, locality } => {
                self.emit_prefetch(*address, *locality);
                Ok(())
            }
            MirInstr::ReadEvent { dest, events } => {
                self.emit_read_event(*dest, events);
                Ok(())
            }
            _ => return None,
        };
        Some(result)
    }

    fn index_address(
        &mut self,
        base: bpc_mir::MirVReg,
        index: bpc_mir::MirVReg,
        scale: u32,
    ) -> String {
        let base_value = self.load_ptr(base);
        let index_value = self.load_i64(index);
        let offset = if scale == 1 {
            index_value
        } else {
            let temp = self.fresh();
            self.push(format!(
                "  {temp} = mul i64 {index_value}, {}",
                i64::from(scale)
            ));
            temp
        };
        let address = self.fresh();
        self.push(format!(
            "  {address} = getelementptr inbounds i8, ptr {base_value}, i64 {offset}"
        ));
        address
    }

    fn emit_func_addr(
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

fn opaque_error(name: &str) -> LlvmError {
    LlvmError::new(format!(
        "LLVM backend does not support opaque operation `{name}`"
    ))
}
