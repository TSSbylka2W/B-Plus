use crate::analysis::FunctionAnalysis;
use crate::context::{FuncSig, Module, function_name};
use crate::error::LlvmError;
use crate::signatures::{function_attributes, param_attributes, return_attributes};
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
    promoted: Vec<bool>,
    ssa_values: Vec<Option<String>>,
}

fn promotable_vregs(function: &MirFunction, count: usize) -> Vec<bool> {
    let mut defs = vec![0_usize; count];
    let mut entry_def = vec![false; count];
    for (block_index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            if let Some(dest) = crate::analysis::dest_of(instr) {
                defs[dest.index()] += 1;
                if block_index == function.entry.index() {
                    entry_def[dest.index()] = true;
                }
            }
        }
    }
    let mut live = vec![false; count];
    for param in &function.params {
        live[param.index()] = true;
    }
    if let Some(sret) = function.sret {
        live[sret.index()] = true;
    }
    (0..count)
        .map(|index| {
            if live[index] {
                defs[index] == 0
            } else {
                defs[index] == 1 && entry_def[index]
            }
        })
        .collect()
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
        let promoted = promotable_vregs(function, analysis.vtypes.len());
        let ssa_values = vec![None; analysis.vtypes.len()];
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
            promoted,
            ssa_values,
        }
    }

    fn emit_all(&mut self) -> Result<(), LlvmError> {
        self.emit_header();
        self.emit_entry();
        let function = self.function;
        for (block_index, block) in function.blocks.iter().enumerate() {
            self.push(format!("b{block_index}:"));
            for (position, instr) in block.instrs.iter().enumerate() {
                self.emit_instr(block_index, position, instr)?;
            }
            self.emit_terminator(block_index, block.terminator.as_ref())?;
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
            if self.promoted[index] {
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
            if self.promoted[param.index()] {
                self.ssa_values[param.index()] = Some(format!("%p{position}"));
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
            if self.promoted[sret.index()] {
                self.ssa_values[sret.index()] = Some(format!("%p{position}"));
            } else {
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
        self.lines.push("}".to_owned());
        self.lines.join("\n")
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

    pub fn load_reg(&mut self, reg: MirVReg) -> String {
        if self.promoted[reg.index()] {
            return self.ssa_values[reg.index()]
                .clone()
                .unwrap_or_else(|| "poison".to_owned());
        }
        let ty = self.vtype(reg);
        let value = self.fresh();
        self.push(format!(
            "  {value} = load {ty}, ptr %v{}, align 8",
            reg.index()
        ));
        value
    }

    pub fn store_reg(&mut self, reg: MirVReg, value: &str) {
        if self.promoted[reg.index()] {
            self.ssa_values[reg.index()] = Some(value.to_owned());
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
