mod calls;
mod calls_meta;
mod capabilities;
mod capabilities_calls;
mod capabilities_effects;
mod capabilities_walk;
mod cond;
mod cond_refine;
mod cond_util;
mod domain;
mod domain_types;
mod expr;
mod expr_control;
mod expr_ops;
mod expr_support;
mod flow;
mod flow_let;
mod flow_loop;
mod helpers;
mod index;
mod linearity;
mod linearity_taint;
mod linearity_usage;
mod net_inflight;
mod net_rules;
mod net_wait;
mod place;
mod place_assign;
mod place_bounds;
mod place_compound;
mod place_return;
mod place_store;
mod secret;
mod state;
mod state_join;
mod thread;
mod thread_scan;
mod thread_scope;
mod totality;
mod totality_frame;
mod totality_walk;

use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{
    Block, EntryItem, FireItem, FunctionItem, ItemKind, PipelineItem, Program, StateItem,
    StateMember, Stmt, StmtKind,
};
use bpc_resolver::{DefId, Resolution};
use bpc_typecheck::{CheckedProgram, Ty};
use capabilities::{CapabilityInfo, analyze_capabilities};
use domain::{Interval, ResourceState, State};
use index::{Index, build_index, resolve_type_expr, type_contains_ref};
use linearity::{LinearityInfo, analyze_linearity};
use std::collections::BTreeSet;

pub struct LoopFrame {
    pub breaks: Vec<State>,
    pub continues: Vec<State>,
}

pub fn rule_diagnostics(
    program: &Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
) -> Vec<Diagnostic> {
    let mut rules = Rules::new(program, resolution, checked, file);
    rules.run();
    rules.errors
}

pub struct Rules<'a> {
    pub program: &'a Program,
    pub resolution: &'a Resolution,
    pub checked: &'a CheckedProgram,
    pub file: String,
    pub errors: Vec<Diagnostic>,
    pub index: Index,
    pub linearity: LinearityInfo,
    pub capabilities: CapabilityInfo,
    pub reported: BTreeSet<(String, u32)>,
    pub loops: Vec<LoopFrame>,
    pub return_ty: Ty,
    pub thread: bool,
    pub generic: bool,
    pub unchecked_seen: BTreeSet<DefId>,
}

impl<'a> Rules<'a> {
    fn new(
        program: &'a Program,
        resolution: &'a Resolution,
        checked: &'a CheckedProgram,
        file: &str,
    ) -> Self {
        let index = build_index(program, resolution);
        let linearity = analyze_linearity(program, resolution, &index);
        let capabilities = analyze_capabilities(program, &index);
        Self {
            program,
            resolution,
            checked,
            file: file.to_owned(),
            errors: Vec::new(),
            index,
            linearity,
            capabilities,
            reported: BTreeSet::new(),
            loops: Vec::new(),
            return_ty: Ty::Void,
            thread: false,
            generic: false,
            unchecked_seen: BTreeSet::new(),
        }
    }

    fn run(&mut self) {
        self.check_totality();
        self.check_capabilities();
        let program = self.program;
        for item in program.items() {
            match &item.kind {
                ItemKind::Struct(item_struct) => {
                    for field in &item_struct.fields {
                        if type_contains_ref(&field.ty) {
                            self.report(
                                "E0417",
                                "reference fields are not allowed in structs".to_owned(),
                                field.span,
                                "store an owned value or a raw pointer instead",
                            );
                        }
                    }
                }
                ItemKind::Function(function) => self.check_function(function, item.span),
                ItemKind::Entry(entry) => self.check_entry(entry),
                ItemKind::Global(statement) => self.analyze_global(statement),
                ItemKind::Fire(fire) => self.check_fire(fire),
                ItemKind::State(state) => self.check_state(state),
                ItemKind::Pipeline(pipeline) => self.check_pipeline(pipeline),
                ItemKind::Enum(_) | ItemKind::Import(_) => {}
            }
        }
    }

    fn check_function(&mut self, function: &FunctionItem, item_span: ByteSpan) {
        self.unchecked_seen.clear();
        self.check_frame_budget(function, item_span);
        self.return_ty = resolve_type_expr(&function.return_type, self.resolution);
        self.generic = !function.type_params.is_empty();
        self.thread = self
            .index
            .function_ids
            .get(&function.name)
            .is_some_and(|id| self.index.forbidden.contains(id));
        let mut state = State::default();
        let function_id = self.index.function_ids.get(&function.name).copied();
        for (position, param) in function.params.iter().enumerate() {
            let Some(id) = self.index.local_at(item_span, &param.name) else {
                continue;
            };
            let ty = resolve_type_expr(&param.ty, self.resolution);
            Self::initialize_param(&mut state, id, &ty);
            if function_id
                .is_some_and(|function_id| self.linearity.consumes_resource(function_id, position))
            {
                state
                    .resources
                    .insert(id, ResourceState::Owned(domain::ResourceKind::Unknown));
            }
        }
        let outcome = self.analyze_block(&function.body, state, false);
        if let Some(end_state) = outcome.state {
            self.check_leaks(&end_state, function.body.span);
        }
        self.loops.clear();
    }

    fn initialize_param(state: &mut State, id: DefId, ty: &Ty) {
        state.initialized.insert(id);
        match ty {
            Ty::Int(_) => {
                state.intervals.insert(id, Interval::from_type(ty));
            }
            Ty::Array { length, .. } => {
                state.arrays.insert(id, domain::InitState::All);
                if let Some(length) = length {
                    state.slice_lens.insert(id, *length);
                }
            }
            Ty::Named(_) => {
                state.structs.insert(id, domain::InitState::All);
            }
            _ => {}
        }
        if matches!(ty, Ty::Ref(_) | Ty::MutRef(_)) {
            state.ref_roots.insert(id, domain::RootRef::Param);
        }
    }

    fn check_entry(&mut self, entry: &EntryItem) {
        self.return_ty = Ty::Void;
        self.generic = false;
        self.thread = false;
        self.analyze_body(&entry.body);
    }

    fn check_fire(&mut self, fire: &FireItem) {
        let mut state = State::default();
        for arg in &fire.args {
            let value = self.eval_expr(arg, &mut state, false);
            self.consume_value(&value, &state, arg.span);
        }
    }

    fn check_state(&mut self, state_item: &StateItem) {
        self.return_ty = Ty::Void;
        self.generic = false;
        self.thread = false;
        for member in &state_item.members {
            match member {
                StateMember::Var(statement) => self.analyze_global(statement),
                StateMember::Entry(block) | StateMember::Exit(block) => self.analyze_body(block),
                StateMember::Transition(transition) => {
                    if let Some(guard) = &transition.guard {
                        let _ = self.eval_condition(guard, State::default());
                    }
                    if let Some(body) = &transition.body {
                        self.analyze_body(body);
                    }
                }
            }
        }
    }

    fn check_pipeline(&mut self, pipeline: &PipelineItem) {
        self.return_ty = Ty::Void;
        self.generic = false;
        self.thread = false;
        for resource in &pipeline.resources {
            let outcome = self.analyze_statements(&resource.statements, State::default());
            if let Some(end_state) = outcome.state {
                self.check_leaks(&end_state, ByteSpan::saturating_new(0, 0));
            }
        }
        for pass in &pipeline.passes {
            let outcome = self.analyze_statements(&pass.statements, State::default());
            if let Some(end_state) = outcome.state {
                self.check_leaks(&end_state, ByteSpan::saturating_new(0, 0));
            }
        }
    }

    fn analyze_body(&mut self, block: &Block) {
        let outcome = self.analyze_block(block, State::default(), false);
        if let Some(state) = outcome.state {
            self.check_leaks(&state, block.span);
        }
        self.loops.clear();
    }

    fn analyze_global(&mut self, statement: &Stmt) {
        let StmtKind::Let(let_stmt) = &statement.kind else {
            return;
        };
        if let Some(ty) = &let_stmt.ty
            && type_contains_ref(ty)
        {
            self.report(
                "E0417",
                "references cannot be stored in globals".to_owned(),
                statement.span,
                "store an owned value or pass the reference to a function",
            );
        }
        if let Some(init) = &let_stmt.init {
            let mut state = State::default();
            let value = self.eval_expr(init, &mut state, false);
            self.consume_value(&value, &state, init.span);
        }
    }
}
