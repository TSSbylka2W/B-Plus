use super::Rules;
use super::domain::{
    CheckKind, InitState, Interval, PendingWait, ResourceKind, ResourceState, RootRef,
    SendObligation, State, clamp_interval, fits_interval,
};
use super::index::resolve_type_expr;
use bpc_parser::ast::{Expr, ExprKind};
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
    pub wait_target: Option<PendingWait>,
    pub alloc_size: Option<Interval>,
    pub secret: bool,
    pub tainted: bool,
    pub alloc_root: Option<DefId>,
    pub ref_target: Option<(DefId, bool)>,
    pub thread_token: Option<u32>,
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
            wait_target: None,
            alloc_size: None,
            secret: false,
            tainted: false,
            alloc_root: None,
            ref_target: None,
            thread_token: None,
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
            wait_target: self
                .wait_target
                .clone()
                .filter(|target| other.wait_target.as_ref() == Some(target)),
            alloc_size: (self.alloc_size == other.alloc_size)
                .then(|| self.alloc_size.clone())
                .flatten(),
            secret: self.secret || other.secret,
            tainted: self.tainted || other.tainted,
            alloc_root: self
                .alloc_root
                .filter(|root| other.alloc_root == Some(*root)),
            ref_target: self
                .ref_target
                .filter(|target| other.ref_target == Some(*target)),
            thread_token: self
                .thread_token
                .filter(|token| other.thread_token == Some(*token)),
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
                self.record_loop_exit(state, expr.span, true);
                Value {
                    diverged: true,
                    ..Value::plain()
                }
            }
            ExprKind::Continue => {
                self.record_loop_exit(state, expr.span, false);
                Value {
                    diverged: true,
                    ..Value::plain()
                }
            }
            ExprKind::Try(inner) => {
                let value = self.eval_expr(inner, state, overflow);
                self.check_leaks(state, expr.span);
                value
            }
            ExprKind::Paren(inner) => self.eval_expr(inner, state, overflow),
            ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => self.eval_sizeof(operand),
            ExprKind::Cast { operand, target } => {
                let value = self.eval_expr(operand, state, overflow);
                let target_ty = resolve_type_expr(target, self.resolution);
                let escaping = matches!(target_ty, Ty::Ptr(_) | Ty::String);
                let secret = value.secret
                    || (matches!(target_ty, Ty::String) && self.secret_buffer_arg(operand, state));
                self.consume_value_allowing_resource(&value, state, operand.span, escaping);
                let resource = value.resource.clone();
                let mut result = Self::cast_value(value, &target_ty);
                result.secret = secret;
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

    pub fn eval_identifier(&mut self, expr: &Expr, state: &State) -> Value {
        let Some(id) = self.var_def(expr) else {
            return Value::plain();
        };
        let kind = self.def_kind(id);
        let is_local = matches!(kind, Some(bpc_resolver::DefKind::Local));
        self.check_thread_access(id, state, false, expr.span);
        self.check_ptr_target_access(id, state, false, expr.span);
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
        let ref_root = if matches!(ty, Ty::Ref(_) | Ty::MutRef(_) | Ty::Ptr(_)) {
            match kind {
                Some(bpc_resolver::DefKind::Parameter) => Some(RootRef::Param),
                Some(bpc_resolver::DefKind::Global | bpc_resolver::DefKind::StateVariable) => {
                    Some(RootRef::Global)
                }
                _ if matches!(ty, Ty::Ptr(_)) => state.ref_roots.get(&id).copied(),
                _ => Some(state.ref_roots.get(&id).copied().unwrap_or(RootRef::Local)),
            }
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
            wait_target: None,
            alloc_size: state.alloc_sizes.get(&id).cloned(),
            secret: state.secret_vars.contains(&id),
            tainted: state.tainted_vars.contains(&id)
                || state
                    .alloc_roots
                    .get(&id)
                    .is_some_and(|root| state.tainted_allocs.contains(root))
                || state.tainted_allocs.contains(&id),
            alloc_root: state.alloc_roots.get(&id).copied(),
            ref_target: state.ptr_targets.get(&id).copied(),
            thread_token: state.task_tokens.get(&id).copied(),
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
}
