use super::Rules;
use super::domain::{Bound, Interval, ResourceState, RootRef, State, clamp_interval};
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
            Some(DefKind::Global | DefKind::StateVariable) => RootRef::Global,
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
                if let ExprKind::Index { object, index } = &operand.kind {
                    let _ = self.eval_index(operand, object, index, state, true, false);
                } else if let Some(id) = self.root_var_def(operand)
                    && let Some(ResourceState::Released | ResourceState::Moved) =
                        state.resources.get(&id)
                {
                    let name = self.def_name(id);
                    self.report(
                        "E0413",
                        format!("resource `{name}` is used after it was released"),
                        operand.span,
                        "keep the resource open while borrowing it",
                    );
                }
                Value {
                    ref_root: self.ref_kind_of_place(operand, state),
                    ..Value::plain()
                }
            }
            UnaryOp::Dereference => {
                let value = self.eval_expr(operand, state, overflow);
                self.consume_value(&value, state, operand.span);
                let ty = self.expr_ty(expr);
                let interval = matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty));
                Value {
                    interval,
                    ref_root: value.ref_root,
                    ..Value::plain()
                }
            }
            UnaryOp::Negate => {
                let value = self.eval_expr(operand, state, overflow);
                self.consume_value(&value, state, operand.span);
                let ty = self.expr_ty(expr);
                let interval = value.interval.map_or_else(
                    || matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty)),
                    |iv| {
                        let negated = match (iv.const_lo(), iv.const_hi()) {
                            (Some(lo), Some(hi)) => Interval {
                                lo: Bound::Const(lo.saturating_neg()),
                                hi: Bound::Const(hi.saturating_neg()),
                            },
                            _ => Interval::from_type(&ty),
                        };
                        Some(clamp_interval(negated, &ty))
                    },
                );
                Value {
                    interval,
                    ..Value::plain()
                }
            }
            UnaryOp::Not => {
                let value = self.eval_expr(operand, state, overflow);
                self.consume_value(&value, state, operand.span);
                Value {
                    truth: value.truth.map(|truth| !truth),
                    ..Value::plain()
                }
            }
            UnaryOp::BitNot => {
                let value = self.eval_expr(operand, state, overflow);
                self.consume_value(&value, state, operand.span);
                let ty = self.expr_ty(expr);
                Value {
                    interval: matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty)),
                    ..Value::plain()
                }
            }
        }
    }
}
