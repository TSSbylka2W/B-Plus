mod expr;
mod flow;
mod match_lower;
mod place;
mod plan;
mod plan_machine;
mod plan_stdin;
mod plan_timeout;
mod stmt;

use crate::error::BirError;
use crate::ids::{BlockId, RegId};
use crate::ir::{
    BirBlock, BirConst, BirFunction, BirGlobal, BirInstr, BirProgram, BirReg, BirTerminator,
};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use bpc_hir::{HirFunction, HirFunctionKind, HirLiteral, HirProgram, LocalId};

#[derive(Clone, Copy, Debug)]
pub struct LoopTargets {
    pub break_block: BlockId,
    pub continue_block: BlockId,
}

pub fn lower_program<'a>(hir: &'a HirProgram, file: &'a str) -> Result<BirProgram, BirError> {
    let mut lowerer = Lowerer::new(hir, file);
    let globals = hir
        .globals
        .iter()
        .map(|global| BirGlobal {
            id: global.id,
            def: global.def,
            name: global.name.clone(),
            ty: global.ty.clone(),
            mutable: global.mutable,
        })
        .collect();
    let mut functions = Vec::new();
    for function in &hir.functions {
        if matches!(function.kind, HirFunctionKind::User) {
            functions.push(lowerer.lower_function(function));
        }
    }
    let mut program = BirProgram { globals, functions };
    plan::append_plan_function(&mut lowerer, hir, &mut program);
    if lowerer.errors.is_empty() {
        Ok(program)
    } else {
        Err(BirError::new(lowerer.errors))
    }
}

pub struct Lowerer<'a> {
    pub hir: &'a HirProgram,
    pub file: &'a str,
    pub errors: Vec<Diagnostic>,
    pub regs: Vec<BirReg>,
    pub blocks: Vec<BirBlock>,
    pub current: Option<BlockId>,
    pub local_map: Vec<RegId>,
    pub loops: Vec<LoopTargets>,
    pub current_span: ByteSpan,
    pub spans: Vec<Vec<ByteSpan>>,
}

impl<'a> Lowerer<'a> {
    fn new(hir: &'a HirProgram, file: &'a str) -> Self {
        Self {
            hir,
            file,
            errors: Vec::new(),
            regs: Vec::new(),
            blocks: Vec::new(),
            current: None,
            local_map: Vec::new(),
            loops: Vec::new(),
            current_span: ByteSpan::saturating_new(0, 0),
            spans: Vec::new(),
        }
    }

    fn lower_function(&mut self, function: &HirFunction) -> BirFunction {
        self.regs.clear();
        self.blocks.clear();
        self.current = None;
        self.local_map.clear();
        self.loops.clear();
        self.spans.clear();
        self.current_span = ByteSpan::saturating_new(0, 0);
        for local in &function.locals {
            let reg = self.alloc_reg_qualified(
                local.ty.clone(),
                local.align,
                local.unique,
                local.disjoint,
            );
            self.local_map.push(reg);
        }
        let params = function
            .params
            .iter()
            .map(|local| self.local_reg(*local))
            .collect();
        let entry = self.new_block();
        self.current = Some(entry);
        let _ = self.lower_block(&function.body);
        if self.current.is_some() {
            self.terminate(BirTerminator::Return(None));
        }
        BirFunction {
            id: function.id,
            def: function.def,
            name: function.name.clone(),
            params,
            param_ranges: function.param_ranges.clone(),
            param_min_lengths: function.param_min_lengths.clone(),
            return_range: function.return_range,
            total: function.total,
            secret: function.secret,
            return_type: function.return_type.clone(),
            regs: std::mem::take(&mut self.regs),
            blocks: std::mem::take(&mut self.blocks),
            entry,
            spans: std::mem::take(&mut self.spans),
        }
    }

    pub fn alloc_reg(&mut self, ty: bpc_typecheck::Ty) -> RegId {
        self.alloc_reg_aligned(ty, 1)
    }

    pub fn alloc_reg_aligned(&mut self, ty: bpc_typecheck::Ty, align: u32) -> RegId {
        self.alloc_reg_qualified(ty, align, false, false)
    }

    pub fn alloc_reg_qualified(
        &mut self,
        ty: bpc_typecheck::Ty,
        align: u32,
        unique: bool,
        disjoint: bool,
    ) -> RegId {
        let id = RegId::new(self.regs.len());
        self.regs.push(BirReg {
            ty,
            align: align.max(1),
            unique,
            disjoint,
        });
        id
    }

    pub fn reg_ty(&self, reg: RegId) -> bpc_typecheck::Ty {
        self.regs
            .get(reg.index())
            .map_or(bpc_typecheck::Ty::Any, |entry| entry.ty.clone())
    }

    pub fn local_reg(&self, local: LocalId) -> RegId {
        self.local_map
            .get(local.index())
            .copied()
            .unwrap_or_else(|| RegId::new(0))
    }

    pub fn new_block(&mut self) -> BlockId {
        let id = BlockId::new(self.blocks.len());
        self.blocks.push(BirBlock {
            instrs: Vec::new(),
            terminator: None,
        });
        self.spans.push(Vec::new());
        id
    }

    pub fn ensure_block(&mut self) -> BlockId {
        if let Some(current) = self.current {
            return current;
        }
        let block = self.new_block();
        self.current = Some(block);
        block
    }

    pub fn emit(&mut self, instr: BirInstr) {
        let block = self.ensure_block();
        if let Some(slot) = self.blocks.get_mut(block.index()) {
            slot.instrs.push(instr);
        }
        if let Some(slot) = self.spans.get_mut(block.index()) {
            slot.push(self.current_span);
        }
    }

    pub fn terminate(&mut self, terminator: BirTerminator) {
        if let Some(block) = self.current.take()
            && let Some(slot) = self.blocks.get_mut(block.index())
            && slot.terminator.is_none()
        {
            slot.terminator = Some(terminator);
        }
    }

    pub fn emit_goto(&mut self, target: BlockId) {
        if self.current.is_some() {
            self.terminate(BirTerminator::Goto(target));
        }
    }

    pub fn error(&mut self, code: &str, message: String, span: ByteSpan, help: &str) {
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Bir, message);
        if let Ok(diagnostic) = created {
            self.errors.push(
                diagnostic
                    .with_file(self.file.to_owned())
                    .with_span(span)
                    .with_help(help),
            );
        }
    }

    pub fn emit_const(&mut self, value: BirConst, ty: bpc_typecheck::Ty) -> RegId {
        let dest = self.alloc_reg(ty);
        self.emit(BirInstr::Const { dest, value });
        dest
    }

    pub fn lower_literal(&mut self, literal: &HirLiteral, ty: bpc_typecheck::Ty) -> RegId {
        let value = match literal {
            HirLiteral::Int { value, .. } => BirConst::Int(*value),
            HirLiteral::Float(text) => BirConst::Float(text.clone()),
            HirLiteral::String(text) => BirConst::String(text.clone()),
            HirLiteral::Char(text) => BirConst::Char(text.clone()),
            HirLiteral::Byte(text) => BirConst::Byte(text.clone()),
            HirLiteral::ByteString(text) => BirConst::ByteString(text.clone()),
            HirLiteral::Bool(value) => BirConst::Bool(*value),
            HirLiteral::Null => BirConst::Null,
        };
        self.emit_const(value, ty)
    }
}
