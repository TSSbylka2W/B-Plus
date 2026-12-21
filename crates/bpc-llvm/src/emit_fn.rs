use crate::analysis::FunctionAnalysis;
use crate::context::{FuncSig, Module, function_name};
use crate::error::LlvmError;
use crate::signatures::{function_attributes, param_attributes, return_attributes};
use crate::ssa::SsaPlan;
use crate::support::I64;
use bpc_mir::{InstrFacts, MirFunction, MirProgram, MirVReg};
use std::fmt::Write as _;

#[derive(Clone, Copy)]
pub enum NoAliasList {
    Uncomputed,
    Empty,
    List(usize),
}
pub struct FnEmitter<'a> {
    pub module: &'a mut Module,
    pub function: &'a MirFunction,
    pub sig: FuncSig,
    pub analysis: FunctionAnalysis,
    pub facts: Vec<Vec<InstrFacts>>,
    pub lines: Vec<String>,
    temp: usize,
    label: usize,
    pub(crate) slot_scopes: Vec<Option<usize>>,
    pub(crate) alias_lists: Vec<Option<usize>>,
    pub(crate) noalias_lists: Vec<NoAliasList>,
    pub(crate) ssa: SsaPlan,
    pub(crate) current_block: usize,
    pub(crate) current_pos: usize,
    pub(crate) active_label: String,
    pub(crate) exit_labels: Vec<String>,
    instr_temp_start: usize,
}
pub fn emit_function(
    module: &mut Module,
    program: &MirProgram,
    function: &MirFunction,
) -> Result<String, LlvmError> {
    let sig = module
        .signature(function.id)
        .cloned()
        .ok_or_else(|| LlvmError::new(format!("missing signature for `{}`", function.name)))?;
    let analysis = FunctionAnalysis::new(program, function);
    let facts = bpc_mir::range_facts(function);
    let mut emitter = FnEmitter::new(module, function, sig, analysis, facts);
    emitter.emit_all()?;
    Ok(emitter.finish())
}
impl<'a> FnEmitter<'a> {
    fn new(
        module: &'a mut Module,
        function: &'a MirFunction,
        sig: FuncSig,
        analysis: FunctionAnalysis,
        facts: Vec<Vec<InstrFacts>>,
    ) -> Self {
        let slots = function.slots.len();
        let ssa = SsaPlan::build(function);
        Self {
            module,
            function,
            sig,
            analysis,
            facts,
            lines: Vec::new(),
            temp: 0,
            label: 0,
            slot_scopes: vec![None; slots],
            alias_lists: vec![None; slots],
            noalias_lists: vec![NoAliasList::Uncomputed; slots],
            ssa,
            current_block: 0,
            current_pos: 0,
            active_label: String::new(),
            exit_labels: vec![String::new(); function.blocks.len()],
            instr_temp_start: 0,
        }
    }
    fn emit_all(&mut self) -> Result<(), LlvmError> {
        self.emit_header();
        self.emit_entry();
        let function = self.function;
        for (block_index, block) in function.blocks.iter().enumerate() {
            self.active_label = format!("b{block_index}");
            self.push(format!("b{block_index}:"));
            self.emit_phis(block_index);
            for (position, instr) in block.instrs.iter().enumerate() {
                self.current_block = block_index;
                self.current_pos = position;
                self.emit_instr(block_index, position, instr)?;
            }
            self.current_block = block_index;
            self.current_pos = block.instrs.len();
            self.emit_terminator(block_index, block.terminator.as_ref())?;
            if let Some(slot) = self.exit_labels.get_mut(block_index) {
                slot.clone_from(&self.active_label);
            }
        }
        Ok(())
    }
    fn emit_header(&mut self) {
        let ret_attrs = return_attributes(self.function, &self.sig);
        let mut header = String::from("define ");
        if self.module.is_fast(self.function.id) {
            header.push_str("fastcc ");
        }
        if !ret_attrs.is_empty() {
            header.push_str(&ret_attrs);
            header.push(' ');
        }
        header.push_str(self.sig.ret);
        header.push(' ');
        header.push_str(&function_name(self.function.id));
        header.push('(');
        let param_attrs = param_attributes(self.function, &self.sig);
        let mut params = Vec::with_capacity(self.sig.params.len());
        for (index, ty) in self.sig.params.iter().enumerate() {
            let mut text = (*ty).to_owned();
            if let Some(attribute) = param_attrs.get(index)
                && !attribute.is_empty()
            {
                text.push(' ');
                text.push_str(attribute);
            }
            let _ = write!(text, " %p{index}");
            params.push(text);
        }
        header.push_str(&params.join(", "));
        header.push(')');
        header.push_str(&function_attributes(
            self.function,
            self.module.is_secret(self.function.id),
        ));
        header.push_str(" {");
        self.push(header);
    }
    fn emit_entry(&mut self) {
        self.push("entry:".to_owned());
        for index in 0..self.analysis.vtypes.len() {
            if self.ssa.promoted[index] || !self.ssa.storage[index] {
                continue;
            }
            let ty = self.analysis.vtypes[index];
            self.push(format!("  %v{index} = alloca {ty}, align 8"));
        }
        for (index, slot) in self.function.slots.iter().enumerate() {
            let bytes = slot.bytes.max(1);
            let align = if slot.bytes >= 32 {
                slot.align.max(64)
            } else {
                slot.align.max(1)
            };
            self.push(format!(
                "  %s{index} = alloca [{bytes} x i8], align {align}"
            ));
        }
        for (position, param) in self.function.params.iter().enumerate() {
            if self.ssa.promoted[param.index()] {
                continue;
            }
            let ty = self.vtype(*param);
            self.push(format!(
                "  store {ty} %p{position}, ptr %v{}, align 8",
                param.index()
            ));
        }
        if let Some(sret) = self.function.sret {
            let position = self.function.params.len();
            if !self.ssa.promoted[sret.index()] {
                self.push(format!(
                    "  store ptr %p{position}, ptr %v{}, align 8",
                    sret.index()
                ));
            }
        }
        self.emit_entry_assumes();
        self.push(format!("  br label %b{}", self.function.entry.index()));
    }
    fn finish(mut self) -> String {
        self.resolve_exit_labels();
        self.lines.push("}".to_owned());
        self.lines.join("\n")
    }
    pub(crate) fn begin_instr(&mut self) {
        self.instr_temp_start = self.temp;
    }
    pub fn resolve_exit_labels(&mut self) {
        for (index, label) in self.exit_labels.iter().enumerate() {
            let token = format!("%__exit_{index}__");
            let target = if label.is_empty() {
                format!("%b{index}")
            } else {
                format!("%{label}")
            };
            for line in &mut self.lines {
                if line.contains(&token) {
                    *line = line.replace(&token, &target);
                }
            }
        }
    }

    pub fn push(&mut self, line: String) {
        self.lines.push(line);
    }
    pub fn fresh(&mut self) -> String {
        let id = self.temp;
        self.temp = self.temp.saturating_add(1);
        format!("%t{id}")
    }
    pub fn fresh_label(&mut self, stem: &str) -> String {
        let id = self.label;
        self.label = self.label.saturating_add(1);
        format!("{stem}{id}")
    }
    pub fn vtype(&self, reg: MirVReg) -> &'static str {
        self.analysis
            .vtypes
            .get(reg.index())
            .copied()
            .unwrap_or(I64)
    }
    fn emit_phis(&mut self, block: usize) {
        let phis = self.ssa.phis.get(block).cloned().unwrap_or_default();
        for phi in phis {
            let ty = self.analysis.vtypes.get(phi.var).copied().unwrap_or(I64);
            let preds = self.ssa.preds.get(block).cloned().unwrap_or_default();
            let mut incoming = Vec::with_capacity(preds.len());
            for pred in preds {
                let value = self
                    .ssa
                    .exit
                    .get(pred)
                    .and_then(|row| row.get(phi.var))
                    .and_then(Option::as_deref)
                    .unwrap_or("poison");
                incoming.push(format!("[ {value}, %__exit_{pred}__ ]"));
            }
            if incoming.is_empty() {
                self.push(format!("  {} = freeze {ty} poison", phi.name));
            } else {
                self.push(format!("  {} = phi {ty} {}", phi.name, incoming.join(", ")));
            }
        }
    }

    fn emit_promoted(&mut self, reg: MirVReg, value: &str) {
        let Some(def) = self
            .ssa
            .def_name(self.current_block, self.current_pos)
            .map(str::to_owned)
        else {
            return;
        };
        let fresh = value
            .strip_prefix("%t")
            .and_then(|rest| rest.parse::<usize>().ok())
            .is_some_and(|id| id >= self.instr_temp_start);
        if fresh {
            let prefix = format!("  {value} = ");
            if let Some(line) = self
                .lines
                .iter_mut()
                .rev()
                .find(|line| line.starts_with(&prefix))
            {
                *line = format!("  {def} = {}", &line[prefix.len()..]);
                return;
            }
        }
        let ty = self.vtype(reg);
        self.push(format!("  {def} = freeze {ty} {value}"));
    }

    pub fn store_reg(&mut self, reg: MirVReg, value: &str) {
        if self.ssa.promoted[reg.index()] {
            self.emit_promoted(reg, value);
            return;
        }
        let ty = self.vtype(reg);
        self.push(format!(
            "  store {ty} {value}, ptr %v{}, align 8",
            reg.index()
        ));
    }

    pub fn store_reg_typed(&mut self, reg: MirVReg, value: String, from: &'static str) {
        let to = self.vtype(reg);
        let converted = self.coerce(value, from, to);
        self.store_reg(reg, &converted);
    }
}
