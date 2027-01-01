use super::Lowerer;
use super::plan_machine::PlanIndex;
use super::plan_stdin::stdin_event_names;
use crate::ids::RegId;
use crate::ir::{BirConst, BirFunction, BirInstr, BirProgram, BirTerminator};
use bpc_hir::{BuiltinFunction, FunctionId, HirBlock, HirFunctionKind, HirLocal, HirProgram};
use bpc_resolver::DefId;
use bpc_typecheck::{IntKind, Ty};

pub const ENTRY_NAME: &str = "__bpc_main";

pub fn append_plan_function(lowerer: &mut Lowerer<'_>, hir: &HirProgram, program: &mut BirProgram) {
    let function = lowerer.lower_plan(hir);
    program.functions.push(function);
}

impl Lowerer<'_> {
    fn lower_plan(&mut self, hir: &HirProgram) -> BirFunction {
        self.regs.clear();
        self.blocks.clear();
        self.current = None;
        self.local_map.clear();
        self.loops.clear();
        self.spans.clear();
        self.current_span = bpc_diagnostics::ByteSpan::saturating_new(0, 0);
        let global_maps = hir
            .globals
            .iter()
            .map(|global| self.alloc_scope(&global.locals))
            .collect::<Vec<_>>();
        let entry_maps = hir
            .entries
            .iter()
            .map(|entry| self.alloc_scope(&entry.locals))
            .collect::<Vec<_>>();
        let fire_maps = hir
            .fires
            .iter()
            .map(|fire| self.alloc_scope(&fire.locals))
            .collect::<Vec<_>>();
        let state_maps = hir
            .states
            .iter()
            .map(|state| self.alloc_scope(&state.locals))
            .collect::<Vec<_>>();
        let state_reg = self.alloc_reg(Ty::Int(IntKind::I64));
        let entered_reg = self.alloc_reg(Ty::Int(IntKind::I64));
        let has_timeout = hir
            .states
            .iter()
            .any(|state| state.transitions.iter().any(|item| item.timeout.is_some()));
        let monotonic = has_timeout
            .then(|| {
                hir.functions
                    .iter()
                    .find(|function| {
                        function.kind == HirFunctionKind::Builtin(BuiltinFunction::MonotonicMs)
                    })
                    .map(|function| function.id)
            })
            .flatten();
        let entry = self.new_block();
        self.current = Some(entry);
        self.emit_global_initializers(hir, &global_maps);
        self.emit_user_main(hir);
        for (entry_item, map) in hir.entries.iter().zip(entry_maps.iter()) {
            self.local_map.clone_from(map);
            if self.current.is_some() {
                let _ = self.lower_block(&entry_item.body);
            }
        }
        if hir.states.is_empty() {
            self.finish_return();
            return self.build_function(hir, entry);
        }
        self.init_state_register(state_reg, 0);
        let first_state = &hir.states[0];
        self.set_scope(&state_maps[0]);
        self.emit_blocks(&first_state.entries);
        let initial_settle = self.new_block();
        let stdin_events = stdin_event_names(hir);
        let plan = PlanIndex {
            hir,
            state_maps,
            fire_maps,
            stdin_events,
            state_reg,
            entered_reg,
            monotonic,
        };
        self.emit_entered_now(&plan);
        self.emit_goto(initial_settle);
        self.emit_machine(&plan, initial_settle);
        self.build_function(hir, entry)
    }

    fn alloc_scope(&mut self, locals: &[HirLocal]) -> Vec<RegId> {
        locals
            .iter()
            .map(|local| {
                self.alloc_reg_qualified(
                    local.ty.clone(),
                    local.align,
                    local.unique,
                    local.disjoint,
                )
            })
            .collect()
    }

    fn emit_global_initializers(&mut self, hir: &HirProgram, maps: &[Vec<RegId>]) {
        for (global, map) in hir.globals.iter().zip(maps.iter()) {
            let Some(init) = &global.init else {
                continue;
            };
            self.set_scope(map);
            let value = self.lower_expr(init);
            if self.current.is_some() {
                self.emit(BirInstr::StoreGlobal {
                    global: global.id,
                    value,
                });
            }
        }
    }

    fn emit_user_main(&mut self, hir: &HirProgram) {
        let Some(main) = hir.functions.iter().find(|function| {
            function.name == "main"
                && matches!(function.kind, HirFunctionKind::User)
                && function.params.is_empty()
        }) else {
            return;
        };
        let callee = self.alloc_reg(Ty::Any);
        self.emit(BirInstr::FunctionRef {
            dest: callee,
            function: main.id,
        });
        let dest = self.alloc_reg(main.return_type.clone());
        self.emit(BirInstr::Call {
            dest,
            callee,
            args: Vec::new(),
        });
    }

    fn init_state_register(&mut self, state_reg: RegId, index: usize) {
        let value = self.emit_const(
            BirConst::Int(u128::try_from(index).unwrap_or(u128::MAX)),
            Ty::Int(IntKind::I64),
        );
        self.emit(BirInstr::Copy {
            dest: state_reg,
            source: value,
        });
    }

    pub fn set_scope(&mut self, map: &[RegId]) {
        self.local_map.clear();
        self.local_map.extend_from_slice(map);
    }

    pub fn emit_blocks(&mut self, blocks: &[HirBlock]) {
        for block in blocks {
            if self.current.is_none() {
                return;
            }
            let _ = self.lower_block(block);
        }
    }

    pub fn finish_return(&mut self) {
        if self.current.is_some() {
            self.terminate(BirTerminator::Return(None));
        }
    }

    fn build_function(&mut self, hir: &HirProgram, entry: crate::ids::BlockId) -> BirFunction {
        BirFunction {
            id: FunctionId::new(hir.functions.len()),
            def: DefId::new(0),
            name: ENTRY_NAME.to_owned(),
            params: Vec::new(),
            param_ranges: Vec::new(),
            param_min_lengths: Vec::new(),
            return_range: None,
            total: false,
            secret: false,
            return_type: Ty::Void,
            regs: std::mem::take(&mut self.regs),
            blocks: std::mem::take(&mut self.blocks),
            entry,
            spans: std::mem::take(&mut self.spans),
        }
    }
}
