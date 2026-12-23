use super::Rules;
use super::domain::{InitState, Interval, State};
use super::index::resolve_type_expr;
use bpc_parser::ast::{Block, PipelineItem, StateItem, StateMember, Stmt, StmtKind};
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub(super) fn check_state(&mut self, state_item: &StateItem) {
        self.reset_scopes();
        self.return_ty = Ty::Void;
        self.return_range = None;
        self.declared_ranges.clear();
        self.generic = false;
        self.total = false;
        self.thread = false;
        self.register_state_ranges(state_item);
        let base = self.seed_state(state_item);
        for member in &state_item.members {
            match member {
                StateMember::Var(statement) => self.analyze_global(statement),
                StateMember::Entry(block) | StateMember::Exit(block) => {
                    self.analyze_body_from(block, base.clone());
                }
                StateMember::Transition(transition) => {
                    let state = transition.guard.as_ref().map_or_else(
                        || base.clone(),
                        |guard| self.eval_condition(guard, base.clone()).0,
                    );
                    if let Some(body) = &transition.body {
                        self.analyze_body_from(body, state);
                    }
                }
            }
        }
    }

    fn register_state_ranges(&mut self, state_item: &StateItem) {
        for member in &state_item.members {
            let StateMember::Var(statement) = member else {
                continue;
            };
            let StmtKind::Let(let_stmt) = &statement.kind else {
                continue;
            };
            let Some(ty) = &let_stmt.ty else {
                continue;
            };
            let Some(id) = self.index.local_at(statement.span, &let_stmt.name) else {
                continue;
            };
            self.register_range(id, ty);
        }
    }

    fn seed_state(&self, state_item: &StateItem) -> State {
        let mut state = State::default();
        for member in &state_item.members {
            let StateMember::Var(statement) = member else {
                continue;
            };
            let StmtKind::Let(let_stmt) = &statement.kind else {
                continue;
            };
            let Some(id) = self.index.local_at(statement.span, &let_stmt.name) else {
                continue;
            };
            let ty = let_stmt
                .ty
                .as_ref()
                .map_or(Ty::Any, |ty| resolve_type_expr(ty, self.resolution));
            state.initialized.insert(id);
            if let Some(range) = self.declared_ranges.get(&id).cloned() {
                state.intervals.insert(id, range);
            } else if let Some(range) = self.global_ranges.get(&id).cloned() {
                state.intervals.insert(id, range);
            } else if matches!(ty, Ty::Int(_)) {
                state.intervals.insert(id, Interval::from_type(&ty));
            }
            if ty.is_float() {
                state
                    .float_intervals
                    .insert(id, super::float_domain::FloatInterval::from_type(&ty));
            }
            match ty {
                Ty::Array { length, .. } => {
                    state.arrays.insert(id, InitState::All);
                    if let Some(length) = length {
                        state.slice_lens.insert(id, length);
                    }
                }
                Ty::Named(_) => {
                    state.structs.insert(id, InitState::All);
                }
                _ => {}
            }
        }
        state
    }

    pub(super) fn check_pipeline(&mut self, pipeline: &PipelineItem) {
        self.reset_scopes();
        self.return_ty = Ty::Void;
        self.return_range = None;
        self.declared_ranges.clear();
        self.generic = false;
        self.total = false;
        self.thread = false;
        for resource in &pipeline.resources {
            self.analyze_pipeline_section(&resource.statements);
        }
        for pass in &pipeline.passes {
            self.analyze_pipeline_section(&pass.statements);
        }
    }

    fn analyze_pipeline_section(&mut self, statements: &[Stmt]) {
        let outcome = self.analyze_statements(statements, State::default());
        if let Some(end_state) = outcome.state {
            self.check_leaks(&end_state, bpc_diagnostics::ByteSpan::saturating_new(0, 0));
        }
    }

    fn analyze_body_from(&mut self, block: &Block, state: State) {
        let outcome = self.analyze_block(block, state, false);
        if let Some(state) = outcome.state {
            self.check_leaks(&state, block.span);
        }
        self.loops.clear();
    }

    pub(super) fn analyze_body(&mut self, block: &Block) {
        self.analyze_body_from(block, State::default());
    }

    pub(super) fn analyze_global(&mut self, statement: &Stmt) {
        let StmtKind::Let(let_stmt) = &statement.kind else {
            return;
        };
        if let Some(ty) = &let_stmt.ty
            && super::index::type_contains_ref(ty)
        {
            self.report(
                "E0417",
                "references and slices cannot be stored in globals".to_owned(),
                statement.span,
                "store an owned value or pass the borrow to a function",
            );
        }
        if let Some(init) = &let_stmt.init {
            let mut state = State::default();
            let value = self.eval_expr(init, &mut state, false);
            let range = self
                .index
                .local_at(statement.span, &let_stmt.name)
                .and_then(|id| {
                    self.global_ranges
                        .get(&id)
                        .or_else(|| self.declared_ranges.get(&id))
                        .cloned()
                });
            if let Some(range) = range {
                self.check_range_value(value.interval.as_ref(), &range, init.span, "initial value");
            }
            self.consume_value(&value, &state, init.span);
        }
    }
}
