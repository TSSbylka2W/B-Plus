use super::Rules;
use super::domain::{InitState, Interval, State};
use super::expr::ResourceRef;
use bpc_parser::ast::{AssignOp, Expr, ExprKind};
use bpc_resolver::DefKind;

struct AssignContext<'a> {
    expr: &'a Expr,
    target: &'a Expr,
    op: AssignOp,
    rhs: &'a Expr,
    overflow: bool,
}

impl Rules<'_> {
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
        self.check_thread_access(id, state, true, target.span);
        self.check_ptr_target_access(id, state, true, target.span);
        let range = self
            .declared_ranges
            .get(&id)
            .cloned()
            .or_else(|| self.global_ranges.get(&id).cloned());
        let simple = *op == AssignOp::Assign;
        let old = if simple {
            None
        } else {
            Some(self.eval_identifier(target, state))
        };
        let value = self.eval_expr(rhs, state, *overflow);
        let declared_ty = self.expr_ty(target);
        if simple {
            self.store_var_value(
                id,
                value,
                state,
                rhs.span,
                &super::place_store::StoreTarget {
                    allow_unchecked: true,
                    range: range.as_ref(),
                    ty: &declared_ty,
                },
            );
        } else if declared_ty.is_float() {
            let old_value = old.unwrap_or_default();
            let left = Self::float_of(&old_value, &declared_ty);
            let right = Self::float_of(&value, &declared_ty);
            let result = self.float_compound_result(context.expr.span, *op, &left, &right);
            state.float_intervals.insert(id, result);
            state.initialized.insert(id);
            state.invalidate_relations(id);
            state.unchecked.remove(&id);
        } else {
            self.consume_value(&value, state, rhs.span);
            let old_value = old.unwrap_or_default();
            let ty = self.int_ty(target);
            let operands = super::place_compound::CompoundOperands {
                op: *op,
                left: old_value.interval,
                right: value.interval,
                ty: &ty,
                span: context.expr.span,
                rhs,
            };
            let interval = self.compound_interval(operands, state);
            if let Some(range) = &range {
                self.check_range_value(interval.as_ref(), range, rhs.span, "assigned value");
                state.intervals.insert(id, range.clone());
            } else if let Some(interval) = interval {
                state.intervals.insert(id, interval);
            }
            state.initialized.insert(id);
            state.invalidate_relations(id);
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
        if let Some(root) = self.root_var_def(object) {
            self.check_thread_access(root, state, true, target.span);
            self.check_ptr_target_access(root, state, true, target.span);
            self.check_alloc_var_access(
                root,
                super::domain::ThreadAccess::write(),
                state,
                target.span,
            );
        }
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
            self.check_thread_access(root, state, true, context.target.span);
            self.check_ptr_target_access(root, state, true, context.target.span);
            self.check_alloc_var_access(
                root,
                super::domain::ThreadAccess::write(),
                state,
                context.target.span,
            );
            state.initialized.insert(root);
            if self.def_kind(root) == Some(DefKind::Local) && !self.pointer_rooted_place(object) {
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
        if let Some(pointer) = self.root_var_def(operand) {
            self.check_thread_access(pointer, state, true, context.target.span);
            self.check_ptr_target_access(pointer, state, true, context.target.span);
            self.check_alloc_var_access(
                pointer,
                super::domain::ThreadAccess::write(),
                state,
                context.target.span,
            );
        }
        let pointer = self.eval_expr(operand, state, context.overflow);
        self.consume_value(&pointer, state, operand.span);
        let value = self.eval_expr(context.rhs, state, context.overflow);
        self.consume_value(&value, state, context.rhs.span);
    }
}
