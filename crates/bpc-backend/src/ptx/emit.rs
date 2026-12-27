use crate::error::BackendError;
use crate::ptx::emit_fuse::{fusion_map, is_fused_dest};
use crate::ptx::types::{is_64, param_decl, param_load, reg, vreg_ty};
use bpc_mir::{MirFunction, MirInstr, MirTerminator, MirVReg};
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

pub(crate) struct FnEmit<'a> {
    pub(crate) function: &'a MirFunction,
    pub(crate) out: String,
    pub(crate) base: usize,
    pub(crate) fused: HashSet<MirVReg>,
    pub(crate) mul_map: HashMap<MirVReg, (MirVReg, MirVReg, MirVReg)>,
    pub(crate) labels: usize,
}

pub(crate) fn emit_function(function: &MirFunction) -> Result<String, BackendError> {
    let (mul_map, fused) = fusion_map(function);
    let mut emitter = FnEmit {
        function,
        out: String::new(),
        base: function.vregs.len(),
        fused,
        mul_map,
        labels: 0,
    };
    emitter.emit_header()?;
    emitter.emit_body()?;
    Ok(emitter.out)
}

impl FnEmit<'_> {
    pub(crate) fn tmp_r(&self, slot: usize) -> String {
        format!("%r{}", self.base + slot)
    }

    pub(crate) fn tmp_rd(&self, slot: usize) -> String {
        format!("%rd{}", self.base + slot)
    }

    pub(crate) fn next_label(&mut self, prefix: &str) -> String {
        self.labels += 1;
        format!("{prefix}{}", self.labels)
    }

    fn emit_header(&mut self) -> Result<(), BackendError> {
        let decls: Vec<String> = self
            .function
            .params
            .iter()
            .enumerate()
            .map(|(index, param)| param_decl(&vreg_ty(self.function, *param), index))
            .collect();
        let _ = writeln!(
            self.out,
            ".visible .entry {}({}) {{",
            self.function.name,
            decls.join(", ")
        );
        for (index, slot) in self.function.slots.iter().enumerate() {
            let align = slot.align.max(1);
            let _ = writeln!(
                self.out,
                "    .local .align {align} .b8 __slot{index}[{}];",
                slot.bytes
            );
        }
        let count = self.base + 8;
        let _ = writeln!(
            self.out,
            "    .reg .b32 %r<{count}>;\n    .reg .b64 %rd<{count}>;\n    .reg .f32 %f<{count}>;\n    .reg .f64 %fd<{count}>;\n    .reg .pred %p<8>;"
        );
        for (index, param) in self.function.params.iter().enumerate() {
            let ty = vreg_ty(self.function, *param);
            let target = reg(&ty, param.index());
            let _ = write!(self.out, "{}", param_load(&ty, index, &target));
        }
        Ok(())
    }

    fn emit_body(&mut self) -> Result<(), BackendError> {
        for (block_index, block) in self.function.blocks.iter().enumerate() {
            let _ = writeln!(self.out, "Lb{block_index}:");
            for instr in &block.instrs {
                self.emit_instr(instr)?;
            }
            self.emit_terminator(block.terminator.as_ref())?;
        }
        self.out.push_str("}\n");
        Ok(())
    }

    fn emit_instr(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        if is_fused_dest(self, instr) {
            return Ok(());
        }
        match instr {
            MirInstr::Const { dest, value } => self.emit_const(*dest, value),
            MirInstr::Copy { dest, source } => {
                let ty = vreg_ty(self.function, *dest);
                let target = reg(&ty, dest.index());
                let src = reg(&vreg_ty(self.function, *source), source.index());
                if target != src {
                    let _ = writeln!(self.out, "    mov.{} {target}, {src};", move_suffix(&ty));
                }
                Ok(())
            }
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => self.emit_binary(*dest, *op, *left, *right),
            MirInstr::Unary { dest, op, operand } => self.emit_unary(*dest, *op, *operand),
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
            } => self.emit_select(*dest, *condition, *then_value, *else_value),
            MirInstr::Index {
                dest,
                base,
                index,
                scale,
            } => self.emit_index(*dest, *base, *index, *scale),
            MirInstr::Offset { dest, base, bytes } => {
                let target = reg(&vreg_ty(self.function, *dest), dest.index());
                let src = reg(&vreg_ty(self.function, *base), base.index());
                if *bytes >= 0 {
                    let _ = writeln!(self.out, "    add.u64 {target}, {src}, {bytes};");
                } else {
                    let _ = writeln!(self.out, "    sub.u64 {target}, {src}, {};", -bytes);
                }
                Ok(())
            }
            MirInstr::SlotAddr { dest, slot } => {
                let target = reg(&vreg_ty(self.function, *dest), dest.index());
                let _ = writeln!(self.out, "    mov.u64 {target}, __slot{};", slot.index());
                Ok(())
            }
            MirInstr::Load { dest, address, ty } => self.emit_load(*dest, *address, ty),
            MirInstr::Store { address, value, ty } => self.emit_store(*address, *value, ty),
            MirInstr::MemCopy {
                dest,
                source,
                bytes,
            } => self.emit_mem_copy(*dest, *source, *bytes),
            MirInstr::Zero { address, bytes } => self.emit_zero(*address, *bytes),
            MirInstr::Prefetch { address, .. } => {
                let space = self.space_of(*address);
                let addr = reg(&vreg_ty(self.function, *address), address.index());
                let _ = writeln!(self.out, "    prefetch.{space}.L2 [{addr}];");
                Ok(())
            }
            MirInstr::BoundsCheck { .. } => Ok(()),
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
            other => Err(BackendError::new(format!(
                "kernel `{}`: unsupported instruction {other:?}",
                self.function.name
            ))),
        }
    }

    fn emit_terminator(&mut self, terminator: Option<&MirTerminator>) -> Result<(), BackendError> {
        match terminator {
            Some(MirTerminator::Goto(target)) => {
                let _ = writeln!(self.out, "    bra Lb{};", target.index());
            }
            Some(MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            }) => {
                let cond = reg(&vreg_ty(self.function, *condition), condition.index());
                let _ = writeln!(self.out, "    setp.ne.b32 %p1, {cond}, 0;");
                let _ = writeln!(self.out, "    @%p1 bra Lb{};", then_block.index());
                let _ = writeln!(self.out, "    bra Lb{};", else_block.index());
            }
            Some(MirTerminator::Return(_)) | None => self.out.push_str("    ret;\n"),
            Some(MirTerminator::Unreachable) => self.out.push_str("    trap;\n"),
        }
        Ok(())
    }

    pub(crate) fn space_of(&self, vreg: MirVReg) -> &'static str {
        let mut current = vreg;
        for _ in 0..64 {
            if self.function.params.contains(&current) {
                return "global";
            }
            let mut next: Option<MirVReg> = None;
            for block in &self.function.blocks {
                for instr in &block.instrs {
                    match instr {
                        MirInstr::SlotAddr { dest, .. } if *dest == current => return "local",
                        MirInstr::GlobalAddr { dest, .. } if *dest == current => return "global",
                        MirInstr::Index { dest, base, .. }
                        | MirInstr::Offset { dest, base, .. }
                            if *dest == current =>
                        {
                            next = Some(*base);
                        }
                        MirInstr::Copy { dest, source } if *dest == current => {
                            next = Some(*source);
                        }
                        _ => {}
                    }
                }
                if next.is_some() {
                    break;
                }
            }
            let Some(base) = next else {
                return "global";
            };
            current = base;
        }
        "global"
    }
}

fn move_suffix(ty: &Ty) -> &'static str {
    match ty {
        Ty::F32 => "f32",
        Ty::F64 => "f64",
        _ if is_64(ty) => "b64",
        _ => "b32",
    }
}
