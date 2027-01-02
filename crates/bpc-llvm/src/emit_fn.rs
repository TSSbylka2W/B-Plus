use crate::analysis::FunctionAnalysis;
use crate::context::{FuncSig, Module, function_name};
use crate::error::LlvmError;
use crate::signatures::{function_attributes, param_attributes, return_attributes};
use crate::ssa::SsaPlan;
use crate::support::I64;
use bpc_mir::{InstrFacts, MirFunction, MirProgram, MirVReg};
use bpc_typecheck::Ty;
use std::collections::HashMap;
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
    pub(crate) origin_scopes: Vec<Option<usize>>,
    pub(crate) origin_alias_lists: Vec<Option<usize>>,
    pub(crate) origin_noalias_lists: Vec<NoAliasList>,
    pub(crate) ssa: SsaPlan,
    pub(crate) current_block: usize,
    pub(crate) current_pos: usize,
    pub(crate) active_label: String,
    pub(crate) exit_labels: Vec<String>,
    pub(crate) bool_cond: HashMap<String, String>,
    pub(crate) value_alias: HashMap<String, String>,
    pub(crate) instr_temp_start: usize,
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
    let facts = analysis.facts.clone();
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
        let origins = analysis.origins.len();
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
            origin_scopes: vec![None; origins],
            origin_alias_lists: vec![None; origins],
            origin_noalias_lists: vec![NoAliasList::Uncomputed; origins],
            ssa,
            current_block: 0,
            current_pos: 0,
            active_label: String::new(),
            exit_labels: vec![String::new(); function.blocks.len()],
            bool_cond: HashMap::new(),
            value_alias: HashMap::new(),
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
            self.emit_profile_hit(block_index);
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
        self.rewrite_aliases();
        self.remove_unused_zext();
        Ok(())
    }
    fn emit_header(&mut self) {
        let ret_attrs = return_attributes(self.function, &self.sig);
        let mut header = String::from("define ");
        if self.function.name != "__bpc_main" {
            header.push_str("internal ");
        }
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
    pub fn is_unsigned(&self, reg: MirVReg) -> bool {
        matches!(
            self.function.vregs.get(reg.index()).map(|info| &info.ty),
            Some(Ty::Int(kind)) if !kind.is_signed()
        )
    }
}
