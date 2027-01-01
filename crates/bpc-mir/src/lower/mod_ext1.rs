use super::{
    BirFunction, BirTerminator, ByteSpan, Diagnostic, HashMap, HirProgram, Lowerer, MirBlock,
    MirBlockId, MirFunction, MirInstr, MirTerminator, MirVReg, Severity, Stage, Storage, Ty,
};
use crate::debug_info::MirDebugFunction;
impl<'a> Lowerer<'a> {
    pub(crate) fn new(hir: &'a HirProgram, file: &'a str) -> Self {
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
            collect_debug: false,
            debug_current: ByteSpan::saturating_new(0, 0),
            debug_blocks: Vec::new(),
            debug_functions: Vec::new(),
        }
    }
    fn reset_lowering_state(&mut self, function: &BirFunction) {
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
        self.debug_blocks = vec![Vec::new(); function.blocks.len()];
        self.debug_current = ByteSpan::saturating_new(0, 0);
    }

    pub(crate) fn lower_function(&mut self, function: &BirFunction) -> MirFunction {
        self.reset_lowering_state(function);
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
            let storage = self.allocate_storage(reg, promoted);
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
        self.debug_entry_span(function);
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
            for (position, instr) in block.instrs.iter().enumerate() {
                self.debug_instruction_span(function, index, position);
                self.lower_instr(instr);
            }
            if let Some(terminator) = &block.terminator {
                self.lower_terminator(terminator);
            }
        }
        self.record_debug_function(function);
        let metadata = self
            .hir
            .functions
            .iter()
            .find(|item| item.id == function.id);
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
            algebra: metadata.map_or(bpc_hir::AlgebraMode::None, |item| item.algebra),
            neuro_flags: metadata.map_or(bpc_hir::NeuroFlags::NONE, |item| item.neuro_flags),
            sret: self.sret,
            return_type: function.return_type.clone(),
            vregs: std::mem::take(&mut self.vregs),
            slots: std::mem::take(&mut self.slots),
            blocks: std::mem::take(&mut self.blocks),
            entry: MirBlockId::new(function.entry.index()),
        }
    }
    fn debug_entry_span(&mut self, function: &BirFunction) {
        self.debug_current = function
            .spans
            .get(function.entry.index())
            .and_then(|spans| spans.first().copied())
            .unwrap_or_else(|| ByteSpan::saturating_new(0, 0));
    }

    fn debug_instruction_span(&mut self, function: &BirFunction, block: usize, position: usize) {
        if self.collect_debug {
            self.debug_current = function
                .spans
                .get(block)
                .and_then(|spans| spans.get(position))
                .copied()
                .unwrap_or_else(|| ByteSpan::saturating_new(0, 0));
        }
    }

    fn record_debug_function(&mut self, function: &BirFunction) {
        if self.collect_debug {
            self.debug_functions.push(MirDebugFunction {
                id: function.id,
                name: function.name.clone(),
                blocks: std::mem::take(&mut self.debug_blocks),
            });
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
            if self.collect_debug
                && let Some(spans) = self.debug_blocks.get_mut(block.index())
            {
                spans.push(self.debug_current);
            }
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
