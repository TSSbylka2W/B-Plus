use crate::error::BackendError;
use crate::ptx::uni::Uni;
use bpc_mir::{MirInstr, MirTerminator};
use std::fmt::Write;

impl Uni<'_> {
    pub(super) fn emit_body(&mut self) -> Result<(), BackendError> {
        let entry = self.function.entry.index();
        let _ = writeln!(self.out, "    bra L{entry};");
        let blocks = self.function.blocks.clone();
        for (block_index, block) in blocks.iter().enumerate() {
            let _ = writeln!(self.out, "L{block_index}:");
            for instr in &block.instrs {
                if self.fma.should_skip(instr) {
                    continue;
                }
                self.emit_instr(instr)?;
            }
            self.emit_terminator(block.terminator.as_ref());
        }
        Ok(())
    }

    fn emit_vector_instr(&mut self, instr: &MirInstr) -> Option<Result<(), BackendError>> {
        match instr {
            MirInstr::VectorBinary {
                dest,
                op,
                left,
                right,
                ty,
            } => Some(self.emit_vector_binary(*dest, *op, *left, *right, ty)),
            MirInstr::VectorUnary {
                dest,
                op,
                operand,
                ty,
            } => Some(self.emit_vector_unary(*dest, *op, *operand, ty)),
            MirInstr::VectorCompare {
                dest,
                op,
                left,
                right,
                ty,
            } => Some(self.emit_vector_compare(*dest, *op, *left, *right, ty)),
            _ => None,
        }
    }

    fn emit_instr(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        if let Some(result) = self.emit_vector_instr(instr) {
            return result;
        }
        if let Some(result) = self.emit_plain_instr(instr) {
            return result;
        }
        match instr {
            MirInstr::SlotAddr { dest, slot } => {
                self.emit_slot_addr(*dest, slot.index());
                Ok(())
            }
            MirInstr::GlobalAddr { dest, global } => {
                self.emit_global_addr(*dest, global.index());
                Ok(())
            }
            MirInstr::Index {
                dest,
                base,
                index,
                scale,
            } => {
                self.emit_index(*dest, *base, *index, *scale);
                Ok(())
            }
            MirInstr::Offset { dest, base, bytes } => {
                self.emit_offset(*dest, *base, *bytes);
                Ok(())
            }
            MirInstr::Load { dest, address, ty } => self.emit_load(*dest, *address, ty),
            MirInstr::Store { address, value, ty } => self.emit_store(*address, *value, ty),
            MirInstr::LoadBe {
                dest,
                address,
                kind,
            } => self.emit_load_be(*dest, *address, *kind),
            MirInstr::StoreBe {
                address,
                value,
                kind,
            } => self.emit_store_be(*address, *value, *kind),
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
            MirInstr::VectorSimd {
                dest,
                kind,
                left,
                right,
                ty,
            } => self.emit_vector_simd(*dest, *kind, *left, *right, ty),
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
            MirInstr::Prefetch { address, .. } => {
                self.emit_prefetch(*address);
                Ok(())
            }
            other => Err(BackendError::new(format!(
                "kernel `{}`: unsupported MIR instruction in universal PTX emitter: {other:?}",
                self.function.name
            ))),
        }
    }

    fn emit_plain_instr(&mut self, instr: &MirInstr) -> Option<Result<(), BackendError>> {
        Some(match instr {
            MirInstr::Const { dest, value } => self.emit_const(*dest, value),
            MirInstr::Copy { dest, source } => self.emit_copy(*dest, *source),
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => self.emit_binary(*dest, *op, *left, *right),
            MirInstr::MulHigh { dest, left, right } => self.emit_mul_high(*dest, *left, *right),
            MirInstr::Unary { dest, op, operand } => {
                self.emit_unary(*dest, *op, *operand);
                Ok(())
            }
            MirInstr::Cast {
                dest,
                operand,
                target,
            } => self.emit_cast(*dest, *operand, target),
            MirInstr::Select {
                dest,
                condition,
                then_value,
                else_value,
            } => {
                self.emit_select(*dest, *condition, *then_value, *else_value);
                Ok(())
            }
            MirInstr::BoundsCheck { .. } | MirInstr::FuncAddr { .. } => Ok(()),
            MirInstr::Call {
                dest,
                callee,
                args,
                sret: _,
            } => self.emit_call(*dest, *callee, args),
            _ => return None,
        })
    }

    fn emit_terminator(&mut self, terminator: Option<&MirTerminator>) {
        match terminator {
            Some(MirTerminator::Goto(target)) => {
                let _ = writeln!(self.out, "    bra L{};", target.index());
            }
            Some(MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            }) => {
                let cond = self.reg_of(*condition);
                let pred = self.new_p();
                let cond_ty = self.vty(*condition);
                if crate::ptx::types::is_64(&cond_ty) || crate::ptx::types::is_pointer(&cond_ty) {
                    let _ = writeln!(self.out, "    setp.ne.b64 {pred}, {cond}, 0;");
                } else {
                    let _ = writeln!(self.out, "    setp.ne.b32 {pred}, {cond}, 0;");
                }
                let _ = writeln!(self.out, "    @{pred} bra L{};", then_block.index());
                let _ = writeln!(self.out, "    bra L{};", else_block.index());
            }
            Some(MirTerminator::Return(_)) | None => self.out.push_str("    ret;\n"),
            Some(MirTerminator::Unreachable) => self.out.push_str("    trap;\n"),
        }
    }
}
