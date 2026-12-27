use crate::error::BackendError;
use crate::gpu_fma::FmaPlan;
use crate::gpu_inline::{func_targets, inline_for_kernel};
use crate::ptx::types::{is_64, is_pointer, reg, vreg_ty};
use crate::ptx::uni_prep::{
    Space, compute_spaces, emit_narrow_normalize, global_symbol, param_decl, param_load,
};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirInstr, MirProgram, MirTerminator, MirVReg};
use bpc_typecheck::Ty;
use std::collections::HashMap;
use std::fmt::Write;

pub struct Uni<'a> {
    pub program: &'a MirProgram,
    pub function: MirFunction,
    pub builtins: HashMap<FunctionId, BuiltinFunction>,
    pub targets: Vec<Option<FunctionId>>,
    pub out: String,
    pub label_next: usize,
    pub r_next: usize,
    pub rd_next: usize,
    pub f_next: usize,
    pub fd_next: usize,
    pub p_next: usize,
    pub spaces: HashMap<usize, Space>,
    pub uses_shared: bool,
    pub fma: FmaPlan,
}

pub fn emit_function(program: &MirProgram, function: &MirFunction) -> Result<String, BackendError> {
    let inlined = inline_for_kernel(program, function)?;
    let builtins: HashMap<FunctionId, BuiltinFunction> = program.builtins.iter().copied().collect();
    let targets = func_targets(&inlined);
    let spaces = compute_spaces(&inlined, &targets, &builtins);
    let uses_shared = spaces.values().any(|space| *space == Space::Shared);
    let fma = FmaPlan::build(&inlined);
    let count = inlined.vregs.len().saturating_add(2);
    let mut emitter = Uni {
        program,
        function: inlined,
        builtins,
        targets,
        out: String::new(),
        label_next: 0,
        r_next: count,
        rd_next: count,
        f_next: count,
        fd_next: count,
        p_next: 1,
        spaces,
        uses_shared,
        fma,
    };
    emitter.emit_entry()
}

impl Uni<'_> {
    pub fn vty(&self, vreg: MirVReg) -> Ty {
        vreg_ty(&self.function, vreg)
    }

    pub fn reg_of(&self, vreg: MirVReg) -> String {
        reg(&self.vty(vreg), vreg.index())
    }

    pub fn new_r(&mut self) -> String {
        let index = self.r_next;
        self.r_next = self.r_next.saturating_add(1);
        format!("%r{index}")
    }

    pub fn new_rd(&mut self) -> String {
        let index = self.rd_next;
        self.rd_next = self.rd_next.saturating_add(1);
        format!("%rd{index}")
    }

    pub fn new_f(&mut self) -> String {
        let index = self.f_next;
        self.f_next = self.f_next.saturating_add(1);
        format!("%f{index}")
    }

    pub fn new_fd(&mut self) -> String {
        let index = self.fd_next;
        self.fd_next = self.fd_next.saturating_add(1);
        format!("%fd{index}")
    }

    pub fn new_p(&mut self) -> String {
        let index = self.p_next;
        self.p_next = self.p_next.saturating_add(1);
        format!("%p{index}")
    }

    pub fn new_label(&mut self, prefix: &str) -> String {
        let index = self.label_next;
        self.label_next = self.label_next.saturating_add(1);
        format!("L_{prefix}_{index}")
    }

    pub fn space_of(&self, vreg: MirVReg) -> Space {
        self.spaces
            .get(&vreg.index())
            .copied()
            .unwrap_or(Space::Global)
    }

    pub fn builtin_of(&self, callee: MirVReg) -> Option<BuiltinFunction> {
        let target = self.targets.get(callee.index()).copied().flatten()?;
        self.builtins.get(&target).copied()
    }

    fn emit_entry(&mut self) -> Result<String, BackendError> {
        self.emit_body()?;
        let mut text = String::new();
        self.emit_globals(&mut text);
        let params: Vec<String> = self
            .function
            .params
            .iter()
            .enumerate()
            .map(|(index, param)| param_decl(&self.vty(*param), index))
            .collect();
        let _ = writeln!(
            text,
            ".visible .entry {}({}) {{",
            self.function.name,
            params.join(", ")
        );
        for (index, slot) in self.function.slots.iter().enumerate() {
            let align = slot.align.max(4);
            let _ = writeln!(
                text,
                "    .local .align {align} .b8 __slot{index}[{}];",
                slot.bytes
            );
        }
        if self.uses_shared {
            text.push_str("    .shared .align 16 .b8 __gpubuf[16384];\n");
        }
        let _ = writeln!(
            text,
            "    .reg .pred %p<{}>;\n    .reg .b32 %r<{}>;\n    .reg .b64 %rd<{}>;\n    .reg .f32 %f<{}>;\n    .reg .f64 %fd<{}>;",
            self.p_next, self.r_next, self.rd_next, self.f_next, self.fd_next
        );
        for (index, param) in self.function.params.iter().enumerate() {
            let ty = self.vty(*param);
            let target = self.reg_of(*param);
            text.push_str(&param_load(&ty, index, &target));
            emit_narrow_normalize(&mut text, &ty, &target);
        }
        text.push_str(&self.out);
        text.push_str("}\n");
        Ok(text)
    }

    fn emit_globals(&self, text: &mut String) {
        let mut seen = std::collections::BTreeSet::new();
        for block in &self.function.blocks {
            for instr in &block.instrs {
                if let MirInstr::GlobalAddr { global, .. } = instr
                    && seen.insert(global.index())
                    && let Some(item) = self.program.globals.get(global.index())
                {
                    let align = item.align.max(1);
                    let _ = writeln!(
                        text,
                        ".global .align {align} .b8 {}[{}];",
                        global_symbol(&self.function.name, global.index()),
                        item.bytes.max(1)
                    );
                }
            }
        }
    }

    fn emit_body(&mut self) -> Result<(), BackendError> {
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
                if is_64(&cond_ty) || is_pointer(&cond_ty) {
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
