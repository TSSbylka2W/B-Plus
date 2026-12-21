mod instr;
mod memory;
mod place;
mod scan;
mod slice;
use crate::error::MirError;
use crate::ids::{MirBlockId, MirSlotId, MirVReg};
use crate::ir::{
    MirBlock, MirFunction, MirGlobal, MirInstr, MirProgram, MirSlot, MirTerminator, MirVRegInfo,
};
use bpc_bir::{BirFunction, BirProgram, BirTerminator};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use bpc_hir::{BuiltinFunction, FunctionId, GlobalId, HirFunctionKind, HirProgram};
use bpc_typecheck::{LayoutEngine, Ty};
use std::collections::HashMap;
#[derive(Clone, Copy, Debug)]
pub enum Storage {
    Reg(MirVReg),
    Slot(MirSlotId),
}
pub fn lower_program(
    hir: &HirProgram,
    bir: &BirProgram,
    file: &str,
) -> Result<MirProgram, MirError> {
    let mut lowerer = Lowerer::new(hir, file);
    lowerer.global_types = bir
        .globals
        .iter()
        .map(|global| (global.id, global.ty.clone()))
        .collect();
    let globals = bir
        .globals
        .iter()
        .map(|global| {
            let bytes = u32::try_from(lowerer.layouts.size_of(&global.ty)).unwrap_or(u32::MAX);
            let align = u32::try_from(lowerer.layouts.align_of(&global.ty).max(1)).unwrap_or(1);
            let align = if bytes >= 64 { align.max(64) } else { align };
            MirGlobal {
                id: global.id,
                def: global.def,
                name: global.name.clone(),
                ty: global.ty.clone(),
                mutable: global.mutable,
                bytes,
                align,
            }
        })
        .collect();
    let builtins = hir
        .functions
        .iter()
        .filter_map(|function| match function.kind {
            HirFunctionKind::Builtin(kind) => Some((function.id, kind)),
            HirFunctionKind::User => None,
        })
        .collect::<Vec<(FunctionId, BuiltinFunction)>>();
    let mut functions = Vec::with_capacity(bir.functions.len());
    for function in &bir.functions {
        functions.push(lowerer.lower_function(function));
    }
    if lowerer.errors.is_empty() {
        Ok(MirProgram {
            globals,
            functions,
            builtins,
        })
    } else {
        Err(MirError::new(lowerer.errors))
    }
}
pub struct Lowerer<'a> {
    pub hir: &'a HirProgram,
    pub file: &'a str,
    pub layouts: &'a LayoutEngine,
    pub errors: Vec<Diagnostic>,
    pub global_types: HashMap<GlobalId, Ty>,
    pub reg_types: Vec<Ty>,
    pub storages: Vec<Storage>,
    pub vregs: Vec<MirVRegInfo>,
    pub slots: Vec<MirSlot>,
    pub blocks: Vec<MirBlock>,
    pub current: Option<MirBlockId>,
    pub return_type: Ty,
    pub sret: Option<MirVReg>,
    pub addressed: Vec<bool>,
    pub function_refs: HashMap<bpc_bir::RegId, FunctionId>,
    pub bounded_slots: HashMap<MirSlotId, u64>,
    pub bounded_addr: HashMap<MirVReg, u64>,
    pub const_vregs: HashMap<MirVReg, u64>,
}
impl<'a> Lowerer<'a> {
    fn new(hir: &'a HirProgram, file: &'a str) -> Self {
        Self {
            hir,
            file,
            layouts: &hir.layouts,
            errors: Vec::new(),
            global_types: HashMap::new(),
            reg_types: Vec::new(),
            storages: Vec::new(),
            vregs: Vec::new(),
            slots: Vec::new(),
            blocks: Vec::new(),
            current: None,
            return_type: Ty::Void,
            sret: None,
            addressed: Vec::new(),
            function_refs: HashMap::new(),
            bounded_slots: HashMap::new(),
            bounded_addr: HashMap::new(),
            const_vregs: HashMap::new(),
        }
    }
    fn lower_function(&mut self, function: &BirFunction) -> MirFunction {
        self.reg_types = function.regs.iter().map(|reg| reg.ty.clone()).collect();
        self.storages.clear();
        self.vregs.clear();
        self.slots.clear();
        self.blocks.clear();
        self.current = None;
        self.return_type = function.return_type.clone();
        self.sret = None;
        self.addressed = vec![false; function.regs.len()];
        self.function_refs.clear();
        self.bounded_slots.clear();
        self.bounded_addr.clear();
        self.const_vregs.clear();
        for block in &function.blocks {
            for instr in &block.instrs {
                if let bpc_bir::BirInstr::AddressOf { place, .. } = instr
                    && let bpc_bir::PlaceRoot::Reg(reg) = place.root
                    && let Some(slot) = self.addressed.get_mut(reg.index())
                {
                    *slot = true;
                }
            }
        }
        for (index, reg) in function.regs.iter().enumerate() {
            let promoted = self.addressed.get(index).copied().unwrap_or(false);
            let storage = if self.layouts.is_aggregate(&reg.ty) || promoted {
                let bytes = self.layouts.size_of(&reg.ty);
                let align = self.layouts.align_of(&reg.ty);
                Storage::Slot(self.alloc_slot(bytes, align))
            } else {
                Storage::Reg(self.alloc_vreg(reg.ty.clone()))
            };
            self.storages.push(storage);
        }
        for (index, param) in function.params.iter().enumerate() {
            if let Some(min) = function.param_min_lengths.get(index).copied().flatten()
                && let Storage::Slot(slot) = self.storage(*param)
            {
                self.bounded_slots.insert(slot, min);
            }
        }
        if self.layouts.is_aggregate(&function.return_type) {
            self.sret = Some(self.alloc_vreg(Ty::Int(bpc_typecheck::IntKind::U64)));
        }
        let mut params = Vec::with_capacity(function.params.len());
        for param in &function.params {
            let ty = self.reg_type(*param);
            match self.storage(*param) {
                Storage::Reg(vreg) => params.push(vreg),
                Storage::Slot(_) if self.layouts.is_aggregate(&ty) => {
                    let pointer = self.alloc_vreg(Ty::Int(bpc_typecheck::IntKind::U64));
                    params.push(pointer);
                }
                Storage::Slot(_) => params.push(self.alloc_vreg(ty)),
            }
        }
        for _ in 0..function.blocks.len() {
            let _ = self.new_block();
        }
        self.current = Some(MirBlockId::new(function.entry.index()));
        self.zero_slots();
        for (param, lowered) in function.params.iter().zip(params.iter().copied()) {
            let ty = self.reg_type(*param);
            match self.storage(*param) {
                Storage::Slot(slot) if self.layouts.is_aggregate(&ty) => {
                    self.copy_from_address(Storage::Slot(slot), lowered, &ty);
                }
                Storage::Slot(slot) => {
                    let address = self.slot_address(slot);
                    self.store_value(address, lowered, &ty);
                }
                Storage::Reg(_) => {}
            }
        }
        for (index, block) in function.blocks.iter().enumerate() {
            self.current = Some(MirBlockId::new(index));
            for instr in &block.instrs {
                self.lower_instr(instr);
            }
            if let Some(terminator) = &block.terminator {
                self.lower_terminator(terminator);
            }
        }
        MirFunction {
            id: function.id,
            def: function.def,
            name: function.name.clone(),
            params,
            param_ranges: function.param_ranges.clone(),
            param_min_lengths: function.param_min_lengths.clone(),
            return_range: function.return_range,
            total: function.total,
            secret: function.secret,
            sret: self.sret,
            return_type: function.return_type.clone(),
            vregs: std::mem::take(&mut self.vregs),
            slots: std::mem::take(&mut self.slots),
            blocks: std::mem::take(&mut self.blocks),
            entry: MirBlockId::new(function.entry.index()),
        }
    }
    fn lower_terminator(&mut self, terminator: &BirTerminator) {
        let lowered = match terminator {
            BirTerminator::Goto(target) => MirTerminator::Goto(MirBlockId::new(target.index())),
            BirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => MirTerminator::Branch {
                condition: self.reg_vreg(*condition),
                then_block: MirBlockId::new(then_block.index()),
                else_block: MirBlockId::new(else_block.index()),
            },
            BirTerminator::Return(value) => match value {
                Some(value) => {
                    if let Some(sret) = self.sret {
                        let ty = self.reg_type(*value);
                        let storage = self.storage(*value);
                        self.store_value_at(sret, storage, &ty);
                        MirTerminator::Return(None)
                    } else {
                        MirTerminator::Return(Some(self.reg_vreg(*value)))
                    }
                }
                None => MirTerminator::Return(None),
            },
            BirTerminator::Unreachable => MirTerminator::Unreachable,
        };
        if let Some(block) = self.current.take()
            && let Some(slot) = self.blocks.get_mut(block.index())
        {
            slot.terminator = Some(lowered);
        }
    }
    pub fn alloc_vreg(&mut self, ty: Ty) -> MirVReg {
        self.vregs.push(MirVRegInfo { ty });
        MirVReg::new(self.vregs.len().saturating_sub(1))
    }
    pub fn alloc_slot(&mut self, bytes: u64, align: u64) -> MirSlotId {
        let bytes = u32::try_from(bytes.max(1)).unwrap_or(u32::MAX);
        let align = u32::try_from(align.max(1)).unwrap_or(1);
        let align = if bytes >= 64 { align.max(64) } else { align };
        self.slots.push(MirSlot { bytes, align });
        MirSlotId::new(self.slots.len().saturating_sub(1))
    }
    pub fn new_block(&mut self) -> MirBlockId {
        let id = MirBlockId::new(self.blocks.len());
        self.blocks.push(MirBlock {
            instrs: Vec::new(),
            terminator: None,
        });
        id
    }
    pub fn emit(&mut self, instr: MirInstr) {
        if let Some(block) = self.current
            && let Some(slot) = self.blocks.get_mut(block.index())
        {
            slot.instrs.push(instr);
        }
    }
    pub fn storage(&self, reg: bpc_bir::RegId) -> Storage {
        let fallback = Storage::Reg(MirVReg::new(0));
        self.storages.get(reg.index()).copied().unwrap_or(fallback)
    }
    pub fn reg_type(&self, reg: bpc_bir::RegId) -> Ty {
        self.reg_types.get(reg.index()).cloned().unwrap_or(Ty::Any)
    }
    pub fn reg_vreg(&mut self, reg: bpc_bir::RegId) -> MirVReg {
        match self.storage(reg) {
            Storage::Reg(vreg) => vreg,
            Storage::Slot(slot) => {
                let address = self.slot_address(slot);
                let ty = self.reg_type(reg);
                self.load_value(address, &ty)
            }
        }
    }
    pub fn error(&mut self, code: &str, message: String, span: ByteSpan) {
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Mir, message);
        if let Ok(diagnostic) = created {
            self.errors
                .push(diagnostic.with_file(self.file.to_owned()).with_span(span));
        }
    }
}
