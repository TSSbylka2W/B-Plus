use super::Rules;
use super::domain::{InitState, Interval, ResourceState, State};
use super::expr::{ResourceRef, Value};
use super::flow::Outcome;
use super::index::resolve_type_expr;
use bpc_parser::ast::{Expr, ExprKind, Stmt};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;
use std::collections::BTreeSet;
impl Rules<'_> {
    pub(super) fn analyze_let(
        &mut self,
        statement: &Stmt,
        let_stmt: &bpc_parser::ast::LetStmt,
        mut state: State,
    ) -> Outcome {
        let Some(id) = self.index.local_at(statement.span, &let_stmt.name) else {
            if let Some(init) = &let_stmt.init {
                let value = self.eval_expr(init, &mut state, false);
                self.consume_value(&value, &state, init.span);
            }
            return Outcome {
                state: Some(state),
                value: Value::plain(),
            };
        };
        let annotated = let_stmt
            .ty
            .as_ref()
            .map(|ty| resolve_type_expr(ty, self.resolution));
        let init_ty = let_stmt.init.as_ref().map(|expr| self.expr_ty(expr));
        let ty = annotated.or(init_ty).unwrap_or(Ty::Any);
        let declared_range = let_stmt
            .ty
            .as_ref()
            .and_then(|ty| self.register_range(id, ty));
        if let Some(init) = &let_stmt.init {
            let value = self.eval_expr(init, &mut state, false);
            if let Some(range) = &declared_range {
                self.check_range_value(value.interval.as_ref(), range, init.span, "initial value");
            }
            self.install_local(id, &value, &ty, &mut state, init, declared_range.as_ref());
        } else if let Some(range) = declared_range {
            state.intervals.insert(id, range);
        } else {
            match &ty {
                Ty::Array { length, .. } => {
                    state
                        .arrays
                        .insert(id, InitState::Elements(BTreeSet::new()));
                    if let Some(length) = length {
                        state.slice_lens.insert(id, *length);
                    }
                }
                Ty::Named(_) => {
                    state
                        .structs
                        .insert(id, InitState::Members(BTreeSet::new()));
                }
                Ty::Int(_) => {
                    state.intervals.insert(id, Interval::from_type(&ty));
                }
                _ => {}
            }
        }
        Outcome {
            state: Some(state),
            value: Value::plain(),
        }
    }

    fn install_local(
        &self,
        id: DefId,
        value: &Value,
        ty: &Ty,
        state: &mut State,
        init: &Expr,
        declared_range: Option<&Interval>,
    ) {
        state.initialized.insert(id);
        Self::store_value_links(id, value, state);
        if let Some(range) = declared_range {
            state.intervals.insert(id, range.clone());
        } else if let Some(interval) = value.interval.clone() {
            state.intervals.insert(id, interval);
        } else if matches!(ty, Ty::Int(_)) {
            state.intervals.insert(id, Interval::from_type(ty));
        }
        self.install_local_shape(id, value, ty, state, init);
        self.install_local_resource(id, value, state);
        if let Some(kind) = value.unchecked {
            state.unchecked.insert(id, kind);
        }
        state.pending_sends.remove(&id);
        if let Some(send) = &value.send {
            state.pending_sends.insert(id, send.clone());
        }
        state.pending_waits.remove(&id);
        if value.wait_result {
            state.pending_waits.insert(id);
        }
        if let Some(source) = self.root_var_def(init)
            && state.timeouts.contains(&source)
        {
            state.timeouts.insert(id);
        }
        if let Some(root) = value.ref_root {
            state.ref_roots.insert(id, root);
        }
    }

    fn install_local_shape(
        &self,
        id: DefId,
        value: &Value,
        ty: &Ty,
        state: &mut State,
        init: &Expr,
    ) {
        match ty {
            Ty::Array { length, .. } => {
                let shape = value
                    .shape
                    .clone()
                    .unwrap_or_else(|| InitState::Elements(BTreeSet::new()));
                state.arrays.insert(id, shape);
                let fixed = length.or_else(|| {
                    self.root_var_def(init)
                        .and_then(|source| state.slice_lens.get(&source).copied())
                        .or_else(|| match self.expr_ty(init) {
                            Ty::Array {
                                length: Some(length),
                                ..
                            } => Some(length),
                            _ => None,
                        })
                        .or_else(|| match &init.kind {
                            ExprKind::Array(elements) => u64::try_from(elements.len()).ok(),
                            _ => None,
                        })
                });
                if let Some(fixed) = fixed {
                    state.slice_lens.insert(id, fixed);
                }
                if length.is_none()
                    && let Some(source) = self.root_var_def(init)
                {
                    let source_ty = self.expr_ty(init);
                    if let Some(origin) = state.slice_origin.get(&source).copied() {
                        state.slice_origin.insert(id, origin);
                    } else if matches!(source_ty, Ty::Array { length: None, .. })
                        && !state.slice_lens.contains_key(&source)
                    {
                        state.slice_origin.insert(id, source);
                    }
                }
            }
            Ty::Named(_) => {
                let shape = value
                    .shape
                    .clone()
                    .unwrap_or_else(|| InitState::Members(BTreeSet::new()));
                state.structs.insert(id, shape);
            }
            _ => {}
        }
    }

    fn install_local_resource(&self, id: DefId, value: &Value, state: &mut State) {
        match &value.resource {
            Some(ResourceRef::Owned(source)) => {
                let kind = match state.resources.get(source) {
                    Some(ResourceState::Owned(kind)) => Some(*kind),
                    _ => None,
                };
                if *source != id
                    && !self.is_global(*source)
                    && matches!(state.resources.get(source), Some(ResourceState::Owned(_)))
                {
                    state.resources.insert(*source, ResourceState::Moved);
                    state.alloc_sizes.remove(source);
                }
                if let Some(kind) = kind {
                    state.resources.insert(id, ResourceState::Owned(kind));
                }
            }
            Some(ResourceRef::Fresh(kind)) => {
                state.resources.insert(id, ResourceState::Owned(*kind));
            }
            None => {}
        }
    }
}
