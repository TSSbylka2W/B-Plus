use super::Rules;
use super::domain::{InitState, Interval, ResourceState, State};
use super::expr::{ResourceRef, Value};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub(super) fn resource_transfer(&self, id: DefId, state: &mut State) {
        if !matches!(state.resources.get(&id), Some(ResourceState::Owned(_))) {
            return;
        }
        state.alloc_sizes.remove(&id);
        if self.is_global(id) {
            state.resources.remove(&id);
            return;
        }
        state.resources.insert(id, ResourceState::Moved);
    }

    pub(super) fn store_value_links(id: DefId, value: &Value, state: &mut State) {
        match &value.alloc_size {
            Some(size) => {
                state.alloc_sizes.insert(id, size.clone());
            }
            None => {
                state.alloc_sizes.remove(&id);
            }
        }
        match &value.alloc_root {
            Some(root) => {
                state.alloc_roots.insert(id, *root);
            }
            None if value.alloc_size.is_some() => {
                state.alloc_roots.insert(id, id);
            }
            None => {
                state.alloc_roots.remove(&id);
            }
        }
        if value.secret {
            state.secret_vars.insert(id);
        } else {
            state.secret_vars.remove(&id);
        }
        match value.ref_target {
            Some(target) => {
                state.ptr_targets.insert(id, target);
            }
            None => {
                state.ptr_targets.remove(&id);
            }
        }
        match value.thread_token {
            Some(token) => {
                state.task_tokens.insert(id, token);
            }
            None => {
                state.task_tokens.remove(&id);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn store_var_value(
        &mut self,
        id: DefId,
        value: Value,
        state: &mut State,
        span: bpc_diagnostics::ByteSpan,
        allow_unchecked: bool,
        annotated: Option<&Ty>,
        range: Option<&Interval>,
    ) {
        state.initialized.insert(id);
        state.invalidate_relations(id);
        Self::store_value_links(id, &value, state);
        let ty = annotated.cloned().unwrap_or(Ty::Any);
        if let Some(range) = range {
            self.check_range_value(value.interval.as_ref(), range, span, "assigned value");
            state.intervals.insert(id, range.clone());
        } else if let Some(interval) = value.interval.clone() {
            state.intervals.insert(id, interval);
        } else if let Ty::Int(_) = ty {
            state.intervals.insert(id, Interval::from_type(&ty));
        }
        if let Some(shape) = &value.shape {
            if matches!(ty, Ty::Named(_)) {
                state.structs.insert(id, shape.clone());
            } else if matches!(ty, Ty::Array { .. }) || matches!(shape, InitState::Elements(_)) {
                state.arrays.insert(id, shape.clone());
            }
        }
        if let Some(resource) = &value.resource {
            match resource {
                ResourceRef::Owned(source) => {
                    let kind = match state.resources.get(source) {
                        Some(ResourceState::Owned(kind)) => Some(*kind),
                        _ => None,
                    };
                    if *source != id {
                        self.resource_transfer(*source, state);
                    }
                    if let Some(kind) = kind {
                        state.resources.insert(id, ResourceState::Owned(kind));
                    }
                }
                ResourceRef::Fresh(kind) => {
                    state.resources.insert(id, ResourceState::Owned(*kind));
                }
            }
        }
        state.unchecked.remove(&id);
        if let Some(kind) = value.unchecked {
            if allow_unchecked {
                state.unchecked.insert(id, kind);
            } else {
                self.report(
                    "E0416",
                    "unchecked error status is stored without validation".to_owned(),
                    span,
                    "compare the result with a constant before storing it",
                );
            }
        }
        if value.ref_root.is_some() {
            state.ref_roots.remove(&id);
            if let Some(root) = value.ref_root {
                state.ref_roots.insert(id, root);
            }
        }
        state.pending_sends.remove(&id);
        if let Some(send) = value.send {
            state.pending_sends.insert(id, send);
        }
        state.pending_waits.remove(&id);
        if value.wait_result {
            state.pending_waits.insert(id);
        }
    }
}
