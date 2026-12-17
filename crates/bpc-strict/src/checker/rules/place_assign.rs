use super::Rules;
use super::domain::{InitState, Interval, ResourceState, State};
use super::expr::{ResourceRef, Value};
use bpc_parser::ast::{AssignOp, Expr, ExprKind};
use bpc_resolver::{DefId, DefKind};
use bpc_typecheck::Ty;

struct AssignContext<'a> {
    expr: &'a Expr,
    target: &'a Expr,
    op: AssignOp,
    rhs: &'a Expr,
    overflow: bool,
}

impl Rules<'_> {
    pub(super) fn resource_transfer(&self, id: DefId, state: &mut State) {
        if !matches!(state.resources.get(&id), Some(ResourceState::Owned(_))) {
            return;
        }
        if self.is_global(id) {
            state.resources.remove(&id);
            return;
        }
        state.resources.insert(id, ResourceState::Moved);
    }

    fn store_var_value(
        &mut self,
        id: DefId,
        value: Value,
        state: &mut State,
        span: bpc_diagnostics::ByteSpan,
        allow_unchecked: bool,
        annotated: Option<&Ty>,
    ) {
        state.initialized.insert(id);
        let ty = annotated.cloned().unwrap_or(Ty::Any);
        if let Some(interval) = value.interval.clone() {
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

    pub fn eval_assign(
        &mut self,
        expr: &Expr,
        target: &Expr,
        op: AssignOp,
        rhs: &Expr,
        state: &mut State,
        overflow: bool,
    ) {
        let context = AssignContext {
            expr,
            target,
            op,
            rhs,
            overflow,
        };
        if self.thread
            && let Some(root) = self.root_var_def(target)
            && self.is_global(root)
        {
            self.report(
                "E0415",
                "thread code may not write a shared global directly".to_owned(),
                expr.span,
                "use an atomic operation or transfer ownership instead",
            );
        }
        match &target.kind {
            ExprKind::Identifier(_) => self.assign_identifier(&context, state),
            ExprKind::Index { object, index } => self.assign_index(&context, object, index, state),
            ExprKind::Member { object, name } => self.assign_member(&context, object, name, state),
            ExprKind::Unary { operand, .. } => self.assign_deref(&context, operand, state),
            ExprKind::Paren(inner) => {
                self.eval_assign(expr, inner, op, rhs, state, overflow);
            }
            _ => {
                let value = self.eval_expr(rhs, state, overflow);
                self.consume_value(&value, state, rhs.span);
            }
        }
    }

    fn assign_identifier(&mut self, context: &AssignContext<'_>, state: &mut State) {
        let AssignContext {
            target,
            op,
            rhs,
            overflow,
            ..
        } = context;
        let Some(id) = self.var_def(target) else {
            return;
        };
        let simple = *op == AssignOp::Assign;
        let old = if simple {
            None
        } else {
            Some(self.eval_identifier(target, state))
        };
        let value = self.eval_expr(rhs, state, *overflow);
        if simple {
            self.store_var_value(id, value, state, rhs.span, true, None);
        } else {
            self.consume_value(&value, state, rhs.span);
            let old_value = old.unwrap_or_default();
            let ty = self.int_ty(target);
            let interval = self.compound_interval(
                *op,
                old_value.interval,
                value.interval,
                &ty,
                state,
                context.expr.span,
                rhs,
            );
            state.initialized.insert(id);
            if let Some(interval) = interval {
                state.intervals.insert(id, interval);
            }
            state.unchecked.remove(&id);
        }
    }

    fn assign_index(
        &mut self,
        context: &AssignContext<'_>,
        object: &Expr,
        index: &Expr,
        state: &mut State,
    ) {
        let target = context.target;
        let op = context.op;
        let rhs = context.rhs;
        let read = op != AssignOp::Assign;
        let _ = self.eval_index(target, object, index, state, true, read);
        let index_value = self.eval_expr(index, state, true);
        let value = self.eval_expr(rhs, state, context.overflow);
        self.consume_value(&value, state, rhs.span);
        if let Some(root) = self.root_var_def(object) {
            state.initialized.insert(root);
            if let Some(index) = index_value
                .interval
                .as_ref()
                .and_then(Interval::const_lo)
                .filter(|value| *value >= 0)
                .and_then(|value| u64::try_from(value).ok())
            {
                Self::ensure_array_member(state, root, index);
            }
        }
        if value.resource.is_some() {
            self.report(
                "E0429",
                "resources cannot be stored in array elements".to_owned(),
                rhs.span,
                "release the resource and store plain data instead",
            );
        }
        if let Some(ResourceRef::Owned(source)) = value.resource {
            self.resource_transfer(source, state);
        }
    }

    fn assign_member(
        &mut self,
        context: &AssignContext<'_>,
        object: &Expr,
        name: &str,
        state: &mut State,
    ) {
        let rhs = context.rhs;
        if let Some(root) = self.root_var_def(object) {
            state.initialized.insert(root);
            if self.def_kind(root) == Some(DefKind::Local) {
                match state.structs.get_mut(&root) {
                    Some(InitState::Members(members)) => {
                        members.insert(name.to_owned());
                    }
                    Some(InitState::All | InitState::Elements(_)) => {}
                    None => {
                        let mut members = std::collections::BTreeSet::new();
                        members.insert(name.to_owned());
                        state.structs.insert(root, InitState::Members(members));
                    }
                }
            }
        }
        let value = self.eval_expr(rhs, state, context.overflow);
        self.consume_value(&value, state, rhs.span);
        if value.ref_root.is_some() {
            self.report(
                "E0417",
                "references cannot be stored in struct fields".to_owned(),
                context.expr.span,
                "pass the reference directly or store an owned value",
            );
        }
        if value.resource.is_some() {
            self.report(
                "E0429",
                "resources cannot be stored in struct fields".to_owned(),
                rhs.span,
                "release the resource and store plain data instead",
            );
        }
        if let Some(ResourceRef::Owned(source)) = value.resource {
            self.resource_transfer(source, state);
        }
    }

    fn assign_deref(&mut self, context: &AssignContext<'_>, operand: &Expr, state: &mut State) {
        let pointer = self.eval_expr(operand, state, context.overflow);
        self.consume_value(&pointer, state, operand.span);
        let value = self.eval_expr(context.rhs, state, context.overflow);
        self.consume_value(&value, state, context.rhs.span);
    }
}
