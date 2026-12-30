use super::Rules;
use super::domain::{
    Bound, Interval, ResourceState, RootRef, State, clamp_interval, fits_interval,
};
use super::expr::Value;
use bpc_parser::ast::{Expr, ExprKind, UnaryOp};
use bpc_resolver::{DefId, DefKind};
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub fn root_var_def(&self, expr: &Expr) -> Option<DefId> {
        match &expr.kind {
            ExprKind::Identifier(_) => self.var_def(expr),
            ExprKind::Paren(inner) => self.root_var_def(inner),
            ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => {
                self.root_var_def(object)
            }
            ExprKind::Unary {
                op: UnaryOp::Dereference,
                operand,
            } => self.root_var_def(operand),
            _ => None,
        }
    }

    fn base_ref_kind(&self, id: DefId) -> RootRef {
        match self.def_kind(id) {
            Some(DefKind::Parameter) => RootRef::Param,
            Some(DefKind::Global | DefKind::Const | DefKind::StateVariable) => RootRef::Global,
            _ => RootRef::Local,
        }
    }

    fn ref_kind_of_place(&self, operand: &Expr, state: &State) -> Option<RootRef> {
        match &operand.kind {
            ExprKind::Identifier(_) => {
                let id = self.var_def(operand)?;
                if matches!(self.expr_ty(operand), Ty::Ref(_) | Ty::MutRef(_)) {
                    let kind = self.base_ref_kind(id);
                    if kind == RootRef::Local {
                        Some(state.ref_roots.get(&id).copied().unwrap_or(RootRef::Local))
                    } else {
                        Some(kind)
                    }
                } else {
                    Some(self.base_ref_kind(id))
                }
            }
            ExprKind::Paren(inner) => self.ref_kind_of_place(inner, state),
            ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => {
                self.root_var_def(object).map(|id| self.base_ref_kind(id))
            }
            ExprKind::Unary {
                op: UnaryOp::Dereference,
                operand,
            } => self.eval_ref_kind(operand, state),
            _ => None,
        }
    }

    fn eval_ref_kind(&self, operand: &Expr, state: &State) -> Option<RootRef> {
        self.var_def(operand).map_or_else(
            || self.ref_kind_of_place(operand, state),
            |id| {
                let kind = self.base_ref_kind(id);
                if kind == RootRef::Local {
                    state.ref_roots.get(&id).copied()
                } else {
                    Some(kind)
                }
            },
        )
    }

    pub fn eval_unary(
        &mut self,
        expr: &Expr,
        op: UnaryOp,
        operand: &Expr,
        state: &mut State,
        overflow: bool,
    ) -> Value {
        match op {
            UnaryOp::Reference | UnaryOp::MutableReference => {
                self.eval_unary_reference(expr, op, operand, state)
            }
            UnaryOp::Dereference => self.eval_unary_dereference(expr, operand, state, overflow),
            UnaryOp::Negate => self.eval_unary_negate(expr, operand, state, overflow),
            UnaryOp::Not => self.eval_unary_not(operand, state, overflow),
            UnaryOp::BitNot => self.eval_unary_bit_not(expr, operand, state, overflow),
        }
    }

    fn eval_unary_reference(
        &mut self,
        expr: &Expr,
        op: UnaryOp,
        operand: &Expr,
        state: &mut State,
    ) -> Value {
        let mutable = op == UnaryOp::MutableReference;
        if let ExprKind::Index { object, index } = &operand.kind {
            let _ = self.eval_index(operand, object, index, state, true, false);
        } else if let Some(id) = self.root_var_def(operand)
            && let Some(ResourceState::Released | ResourceState::Moved) = state.resources.get(&id)
        {
            let name = self.def_name(id);
            self.report(
                "E0413",
                format!("resource `{name}` is used after it was released"),
                operand.span,
                "keep the resource open while borrowing it",
            );
        }
        let target = self.borrow_target(operand, state);
        if let Some(target) = target {
            self.check_thread_access(target, state, mutable, expr.span);
            if matches!(
                operand.kind,
                ExprKind::Unary {
                    op: UnaryOp::Dereference,
                    ..
                }
            ) {
                let access = if mutable {
                    super::domain::ThreadAccess::write()
                } else {
                    super::domain::ThreadAccess::read()
                };
                self.check_alloc_var_access(target, access, state, expr.span);
            }
        }
        Value {
            ref_root: self.ref_kind_of_place(operand, state),
            ref_target: target.map(|id| (id, mutable)),
            ..Value::plain()
        }
    }

    fn eval_unary_dereference(
        &mut self,
        expr: &Expr,
        operand: &Expr,
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let value = self.eval_expr(operand, state, overflow);
        self.consume_value(&value, state, operand.span);
        let root_secret = self
            .root_var_def(operand)
            .is_some_and(|id| state.secret_vars.contains(&id) || Self::is_secret_alloc(state, id));
        let root_tainted = self.root_var_def(operand).is_some_and(|id| {
            state.tainted_vars.contains(&id)
                || state
                    .alloc_roots
                    .get(&id)
                    .is_some_and(|root| state.tainted_allocs.contains(root))
                || state.tainted_allocs.contains(&id)
        });
        if let Some(pointer) = self.root_var_def(operand) {
            self.check_thread_access(pointer, state, false, operand.span);
            self.check_ptr_target_access(pointer, state, false, operand.span);
            self.check_alloc_var_access(
                pointer,
                super::domain::ThreadAccess::read(),
                state,
                operand.span,
            );
        }
        let ty = self.expr_ty(expr);
        let interval = matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty));
        let float_interval = ty
            .is_float()
            .then(|| super::float_domain::FloatInterval::from_type(&ty));
        Value {
            interval,
            float_interval,
            ref_root: value.ref_root,
            secret: value.secret || root_secret,
            tainted: value.tainted || root_tainted,
            ..Value::plain()
        }
    }

    fn eval_unary_negate(
        &mut self,
        expr: &Expr,
        operand: &Expr,
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let value = self.eval_expr(operand, state, overflow);
        self.consume_value(&value, state, operand.span);
        let ty = self.expr_ty(expr);
        if ty.is_float() {
            let operand_ty = self.expr_ty(operand);
            let source = Self::float_of(&value, &operand_ty);
            let negated = source.negate();
            self.check_float_value(expr.span, &negated, "floating-point negation");
            return Value {
                float_interval: Some(negated),
                secret: value.secret,
                tainted: value.tainted,
                ..Value::plain()
            };
        }
        let raw_negated = value.interval.as_ref().and_then(|iv| {
            let lo = iv.const_lo()?;
            let hi = iv.const_hi()?;
            Some(Interval {
                lo: Bound::Const(hi.saturating_neg()),
                hi: Bound::Const(lo.saturating_neg()),
            })
        });
        if self.total
            && !self.generic
            && raw_negated
                .as_ref()
                .is_none_or(|negated| !fits_interval(negated, &ty))
        {
            self.report(
                "E0446",
                "arithmetic in a total function may overflow".to_owned(),
                expr.span,
                "narrow the operand with a static range so negation fits the integer type",
            );
        }
        let interval = raw_negated
            .map(|negated| clamp_interval(negated, &ty))
            .or_else(|| matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty)));
        Value {
            interval,
            secret: value.secret,
            ..Value::plain()
        }
    }

    fn eval_unary_not(&mut self, operand: &Expr, state: &mut State, overflow: bool) -> Value {
        let value = self.eval_expr(operand, state, overflow);
        self.consume_value(&value, state, operand.span);
        Value {
            truth: value.truth.map(|truth| !truth),
            secret: value.secret,
            ..Value::plain()
        }
    }

    fn eval_unary_bit_not(
        &mut self,
        expr: &Expr,
        operand: &Expr,
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let value = self.eval_expr(operand, state, overflow);
        self.consume_value(&value, state, operand.span);
        let ty = self.expr_ty(expr);
        Value {
            interval: matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty)),
            secret: value.secret,
            ..Value::plain()
        }
    }
}
