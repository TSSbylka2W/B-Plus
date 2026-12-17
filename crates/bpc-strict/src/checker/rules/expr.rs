use super::Rules;
use super::domain::{
    CheckKind, InitState, Interval, ResourceKind, ResourceState, RootRef, SendObligation, State,
    clamp_interval, fits_interval,
};
use super::index::{resolve_named, resolve_type_expr};
use bpc_parser::ast::{Expr, ExprKind, Literal, SizeofOperand};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;

#[derive(Clone, Debug)]
pub enum ResourceRef {
    Owned(DefId),
    Fresh(ResourceKind),
}

#[derive(Clone, Debug, Default)]
pub struct Value {
    pub interval: Option<Interval>,
    pub resource: Option<ResourceRef>,
    pub unchecked: Option<CheckKind>,
    pub shape: Option<InitState>,
    pub ref_root: Option<RootRef>,
    pub truth: Option<bool>,
    pub diverged: bool,
    pub send: Option<SendObligation>,
    pub wait_result: bool,
}

impl Value {
    pub fn int(interval: Interval) -> Self {
        Self {
            interval: Some(interval),
            ..Self::default()
        }
    }

    pub const fn plain() -> Self {
        Self {
            interval: None,
            resource: None,
            unchecked: None,
            shape: None,
            ref_root: None,
            truth: None,
            diverged: false,
            send: None,
            wait_result: false,
        }
    }

    pub fn join(&self, other: &Self) -> Self {
        let interval = match (&self.interval, &other.interval) {
            (Some(left), Some(right)) => Some(left.join(right)),
            _ => None,
        };
        let truth = if self.truth == other.truth {
            self.truth
        } else {
            None
        };
        Self {
            interval,
            resource: self.resource.clone().or_else(|| other.resource.clone()),
            unchecked: self.unchecked.or(other.unchecked),
            shape: self.shape.clone().or_else(|| other.shape.clone()),
            ref_root: self.ref_root.or(other.ref_root),
            truth,
            diverged: self.diverged && other.diverged,
            send: self.send.clone().or_else(|| other.send.clone()),
            wait_result: self.wait_result && other.wait_result,
        }
    }
}

impl Rules<'_> {
    pub fn eval_expr(&mut self, expr: &Expr, state: &mut State, overflow: bool) -> Value {
        match &expr.kind {
            ExprKind::Literal(literal) => self.eval_literal(expr, literal),
            ExprKind::Identifier(_) => self.eval_identifier(expr, state),
            ExprKind::Binary { op, left, right } => {
                self.eval_binary(expr, *op, left, right, state, overflow)
            }
            ExprKind::Unary { op, operand } => self.eval_unary(expr, *op, operand, state, overflow),
            ExprKind::Call { callee, args } => self.eval_call(expr, callee, args, state, overflow),
            ExprKind::Member { object, name } => {
                self.eval_member(expr, object, name, state, overflow)
            }
            ExprKind::Index { object, index } => {
                self.eval_index(expr, object, index, state, overflow, true)
            }
            ExprKind::Array(elements) => self.eval_array(expr, elements, state, overflow),
            ExprKind::StructLiteral { name, fields } => {
                self.eval_struct_literal(expr, name, fields, state, overflow)
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => self.eval_if(condition, then_branch, else_branch.as_deref(), state),
            ExprKind::Match { scrutinee, arms } => self.eval_match(expr, scrutinee, arms, state),
            ExprKind::Block(block) => {
                let outcome = self.analyze_block(block, state.clone(), true);
                Self::apply_outcome(outcome, state)
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    let value = self.eval_expr(start, state, overflow);
                    self.consume_value(&value, state, start.span);
                }
                if let Some(end) = end {
                    let value = self.eval_expr(end, state, overflow);
                    self.consume_value(&value, state, end.span);
                }
                Value::plain()
            }
            ExprKind::Assign { target, op, value } => {
                self.eval_assign(expr, target, *op, value, state, overflow);
                Value::plain()
            }
            ExprKind::Return(value) => {
                self.eval_return(expr, value.as_deref(), state);
                Value {
                    diverged: true,
                    ..Value::plain()
                }
            }
            ExprKind::Break => {
                if let Some(frame) = self.loops.last_mut() {
                    frame.breaks.push(state.clone());
                }
                Value {
                    diverged: true,
                    ..Value::plain()
                }
            }
            ExprKind::Continue => {
                if let Some(frame) = self.loops.last_mut() {
                    frame.continues.push(state.clone());
                }
                Value {
                    diverged: true,
                    ..Value::plain()
                }
            }
            ExprKind::Try(inner) | ExprKind::Paren(inner) => self.eval_expr(inner, state, overflow),
            ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => self.eval_sizeof(operand),
            ExprKind::Cast { operand, target } => {
                let value = self.eval_expr(operand, state, overflow);
                let target_ty = resolve_type_expr(target, self.resolution);
                let escaping = matches!(target_ty, Ty::Ptr(_) | Ty::String);
                self.consume_value_allowing_resource(&value, state, operand.span, escaping);
                let resource = value.resource.clone();
                let mut result = Self::cast_value(value, &target_ty);
                if escaping {
                    if let Some(ResourceRef::Owned(source)) = resource {
                        self.resource_transfer(source, state);
                    }
                    result.resource = None;
                }
                result
            }
        }
    }

    fn eval_literal(&self, expr: &Expr, literal: &Literal) -> Value {
        match literal {
            Literal::Int(text) => {
                let parsed = crate::literal::parse_integer(text)
                    .and_then(|value| i128::try_from(value).ok());
                let interval = parsed.map_or_else(
                    || Interval::from_type(&self.expr_ty(expr)),
                    Interval::constant,
                );
                Value::int(interval)
            }
            Literal::Bool(value) => Value {
                truth: Some(*value),
                ..Value::plain()
            },
            _ => Value::plain(),
        }
    }

    pub fn eval_identifier(&mut self, expr: &Expr, state: &State) -> Value {
        let Some(id) = self.var_def(expr) else {
            return Value::plain();
        };
        let kind = self.def_kind(id);
        let is_local = matches!(kind, Some(bpc_resolver::DefKind::Local));
        if is_local && !state.initialized.contains(&id) {
            let name = self.def_name(id);
            self.report(
                "E0414",
                format!("variable `{name}` is read before it is initialized"),
                expr.span,
                "initialize the variable on every path before reading it",
            );
        }
        match state.resources.get(&id) {
            Some(ResourceState::Released) => {
                let name = self.def_name(id);
                self.report(
                    "E0413",
                    format!("resource `{name}` is used after it was released"),
                    expr.span,
                    "remove the use or keep the resource open until its last use",
                );
            }
            Some(ResourceState::Moved) => {
                let name = self.def_name(id);
                self.report(
                    "E0413",
                    format!("resource `{name}` is used after ownership was transferred"),
                    expr.span,
                    "use the new owner or acquire a fresh resource",
                );
            }
            _ => {}
        }
        let ty = self.expr_ty(expr);
        let interval = state
            .intervals
            .get(&id)
            .cloned()
            .or_else(|| matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty)));
        let resource = match state.resources.get(&id) {
            Some(ResourceState::Owned(_)) => Some(ResourceRef::Owned(id)),
            _ => None,
        };
        let unchecked = state.unchecked.get(&id).copied();
        if unchecked.is_some() {
            self.unchecked_seen.insert(id);
        }
        let ref_root = if matches!(ty, Ty::Ref(_) | Ty::MutRef(_)) {
            Some(match kind {
                Some(bpc_resolver::DefKind::Parameter) => RootRef::Param,
                Some(bpc_resolver::DefKind::Global | bpc_resolver::DefKind::StateVariable) => {
                    RootRef::Global
                }
                _ => state.ref_roots.get(&id).copied().unwrap_or(RootRef::Local),
            })
        } else {
            None
        };
        let shape = match ty {
            Ty::Array { .. } => state.arrays.get(&id).cloned(),
            Ty::Named(_) => state.structs.get(&id).cloned(),
            _ => None,
        };
        Value {
            interval,
            resource,
            unchecked,
            shape,
            ref_root,
            truth: None,
            diverged: false,
            send: None,
            wait_result: false,
        }
    }

    fn cast_value(value: Value, target: &Ty) -> Value {
        let interval = value.interval.map(|interval| {
            if fits_interval(&interval, target) {
                clamp_interval(interval, target)
            } else {
                Interval::from_type(target)
            }
        });
        Value { interval, ..value }
    }

    fn eval_sizeof(&self, operand: &SizeofOperand) -> Value {
        let ty = match operand {
            SizeofOperand::Type(target) => resolve_type_expr(target, self.resolution),
            SizeofOperand::Expr(inner) => {
                if let ExprKind::Identifier(name) = &inner.kind
                    && self.index.ref_at(inner.span).is_none()
                {
                    resolve_named(name, self.resolution)
                } else {
                    self.expr_ty(inner)
                }
            }
        };
        let size = self.checked.layouts().size_of(&ty);
        Value::int(Interval::constant(i128::from(size)))
    }
}
