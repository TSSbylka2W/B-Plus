use super::Rules;
use super::domain::{InitState, Interval, ResourceKind, ResourceState, RootRef, State};
use super::index::resolve_type_expr;
use super::ranges::type_range;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::FunctionItem;
use bpc_resolver::DefId;
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub(super) fn check_function(&mut self, function: &FunctionItem, item_span: ByteSpan) {
        self.unchecked_seen.clear();
        self.declared_ranges.clear();
        self.reset_scopes();
        self.current_clauses.clone_from(&function.clauses);
        self.current_params.clear();
        self.check_frame_budget(function, item_span);
        self.check_performance_attributes(function, item_span);
        self.check_heap_budget(function, item_span);
        self.return_ty = resolve_type_expr(&function.return_type, self.resolution);
        self.return_range = type_range(&function.return_type);
        self.generic = !function.type_params.is_empty();
        self.total = function
            .attributes
            .iter()
            .any(|attribute| attribute.name == "total");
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
            self.current_params.push((param.name.clone(), id));
            let ty = resolve_type_expr(&param.ty, self.resolution);
            let range = self.register_range(id, &param.ty);
            Self::initialize_param(&mut state, id, &ty);
            if let Some((min, _)) = param.ty.as_bounded_bytes()
                && matches!(ty, Ty::Array { length: None, .. })
            {
                state.slice_min_lens.insert(id, min);
            }
            if let Some(range) = range {
                state.intervals.insert(id, range);
            }
            if function_id
                .is_some_and(|function_id| self.linearity.consumes_resource(function_id, position))
            {
                state
                    .resources
                    .insert(id, ResourceState::Owned(ResourceKind::Unknown));
            }
        }
        super::extended::apply_requires(self, function, item_span, &mut state);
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
            Ty::F32 | Ty::F64 => {
                state
                    .float_intervals
                    .insert(id, super::float_domain::FloatInterval::from_type(ty));
            }
            Ty::Array { length, .. } => {
                state.arrays.insert(id, InitState::All);
                if let Some(length) = length {
                    state.slice_lens.insert(id, *length);
                }
            }
            Ty::Named(_) => {
                state.structs.insert(id, InitState::All);
            }
            _ => {}
        }
        if matches!(ty, Ty::Ref(_) | Ty::MutRef(_)) {
            state.ref_roots.insert(id, RootRef::Param);
        }
    }
}
