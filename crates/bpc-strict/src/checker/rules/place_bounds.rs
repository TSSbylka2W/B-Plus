use super::Rules;
use super::domain::{Bound, InitState, Interval, State};
use super::expr::Value;
use bpc_parser::ast::Expr;
use bpc_resolver::DefKind;
use bpc_typecheck::Ty;
impl Rules<'_> {
    fn length_bound(&self, object: &Expr, state: &State) -> Option<Bound> {
        let ty = self.expr_ty(object);
        self.type_length_bound(&ty, object, state)
    }

    fn type_length_bound(&self, ty: &Ty, object: &Expr, state: &State) -> Option<Bound> {
        match ty {
            Ty::Ref(inner) | Ty::MutRef(inner) => self.type_length_bound(inner, object, state),
            Ty::Array {
                length: Some(length),
                ..
            } => Some(Bound::Const(i128::from(*length))),
            Ty::Array { length: None, .. } => {
                let id = self.root_var_def(object)?;
                if let Some(length) = state.slice_lens.get(&id) {
                    return Some(Bound::Const(i128::from(*length)));
                }
                if let Some(length) = state.slice_min_lens.get(&id) {
                    return Some(Bound::Const(i128::from(*length)));
                }
                let origin = state.slice_origin.get(&id).copied().unwrap_or(id);
                Some(Bound::Len(origin, 0))
            }
            _ => None,
        }
    }

    fn report_bounds(&mut self, span: bpc_diagnostics::ByteSpan, message: String, help: &str) {
        if !self.loops.is_empty() && !self.program.allow_legacy_style() {
            self.report(
                "E0521",
                format!("{message} inside a loop; runtime BoundsCheck is forbidden"),
                span,
                "iterate with a static range `i64[0..N]` or guard the index so 0 <= index < length is provable without runtime BoundsCheck",
            );
            return;
        }
        if self.total {
            self.report(
                "E0448",
                format!("{message} in a total function"),
                span,
                "use a static range or guard the index so 0 <= index < length is provable",
            );
        } else {
            self.report("E0411", message, span, help);
        }
    }

    fn check_bounds(
        &mut self,
        span: bpc_diagnostics::ByteSpan,
        object: &Expr,
        index: Option<&Interval>,
        state: &State,
    ) -> bool {
        if matches!(self.expr_ty(object), Ty::Ptr(_)) {
            return true;
        }
        let Some(length) = self.length_bound(object, state) else {
            self.report_bounds(
                span,
                "cannot prove this index is within bounds".to_owned(),
                "index a fixed array or slice with a proven range",
            );
            return false;
        };
        let Some(index) = index else {
            self.report_bounds(
                span,
                "cannot prove this index is within bounds".to_owned(),
                "use an index with a statically known interval",
            );
            return false;
        };
        let lower_ok = match &index.lo {
            Bound::Const(value) => *value >= 0,
            Bound::Len(_, offset) => *offset >= 0,
            Bound::NegInf | Bound::PosInf => false,
        };
        let upper_ok = match (&index.hi, &length) {
            (Bound::Const(high), Bound::Const(length)) => high < length,
            (Bound::Len(a, offset), Bound::Len(b, 0)) => a == b && *offset < 0,
            _ => false,
        };
        if !lower_ok || !upper_ok {
            self.report_bounds(
                span,
                "index may be outside the array bounds".to_owned(),
                "guard the index so 0 <= index < length is provable",
            );
            return false;
        }
        self.record_proven(span);
        true
    }

    pub fn check_member_read(
        &mut self,
        object: &Expr,
        name: &str,
        span: bpc_diagnostics::ByteSpan,
        state: &State,
    ) {
        let Some(root) = self.root_var_def(object) else {
            return;
        };
        if self.def_kind(root) != Some(DefKind::Local) || self.pointer_rooted_place(object) {
            return;
        }
        if let Some(InitState::Members(members)) = state.structs.get(&root)
            && !members.contains(name)
        {
            let owner = self.def_name(root);
            self.report(
                "E0414",
                format!("field `{name}` of `{owner}` may be read before it is initialized"),
                span,
                "assign the field on every path before reading it",
            );
        }
    }

    fn check_element_init(
        &mut self,
        object: &Expr,
        index: Option<&Interval>,
        state: &State,
        span: bpc_diagnostics::ByteSpan,
    ) {
        if matches!(self.expr_ty(object), Ty::Ptr(_)) {
            return;
        }
        let Some(root) = self.root_var_def(object) else {
            return;
        };
        let Some(init) = state.arrays.get(&root) else {
            return;
        };
        let ready = match init {
            InitState::All => true,
            InitState::Elements(set) => index
                .and_then(Interval::const_lo)
                .filter(|value| *value >= 0)
                .and_then(|value| u64::try_from(value).ok())
                .is_some_and(|value| set.contains(&value)),
            InitState::Members(_) => false,
        };
        if !ready {
            let name = self.def_name(root);
            self.report(
                "E0414",
                format!("element of `{name}` may be read before it is initialized"),
                span,
                "initialize every element before reading it",
            );
        }
    }

    pub fn eval_index(
        &mut self,
        expr: &Expr,
        object: &Expr,
        index: &Expr,
        state: &mut State,
        overflow: bool,
        read: bool,
    ) -> Value {
        let is_ptr = matches!(self.expr_ty(object), Ty::Ptr(_));
        let is_array = matches!(self.expr_ty(object), Ty::Array { .. });
        let mut secret = self
            .root_var_def(object)
            .is_some_and(|id| Self::is_secret_alloc(state, id));
        let mut tainted = self.root_var_def(object).is_some_and(|id| {
            state.tainted_vars.contains(&id)
                || state
                    .alloc_roots
                    .get(&id)
                    .is_some_and(|root| state.tainted_allocs.contains(root))
                || state.tainted_allocs.contains(&id)
        });
        if let Some(root) = self.root_var_def(object) {
            self.check_thread_access(root, state, false, expr.span);
            self.check_ptr_target_access(root, state, false, expr.span);
            if read {
                self.check_alloc_var_access(
                    root,
                    super::domain::ThreadAccess::read(),
                    state,
                    expr.span,
                );
            }
        }
        if !(is_array && self.root_var_def(object).is_some()) {
            let value = self.eval_expr(object, state, overflow);
            secret |= value.secret;
            tainted |= value.tainted;
            self.consume_value(&value, state, object.span);
        }
        let index_value = self.eval_expr(index, state, true);
        self.consume_value(&index_value, state, index.span);
        if !is_ptr {
            self.check_bounds(expr.span, object, index_value.interval.as_ref(), state);
        }
        if read {
            self.check_element_init(object, index_value.interval.as_ref(), state, expr.span);
        }
        let ty = self.expr_ty(expr);
        let shape = match ty {
            Ty::Array { .. } | Ty::Named(_) => Some(super::domain::InitState::All),
            _ => None,
        };
        if matches!(ty, Ty::Int(_)) {
            return Value {
                interval: Some(Interval::from_type(&ty)),
                shape,
                secret,
                tainted,
                ..Value::plain()
            };
        }
        if ty.is_float() {
            return Value {
                float_interval: Some(super::float_domain::FloatInterval::from_type(&ty)),
                shape,
                secret,
                tainted,
                ..Value::plain()
            };
        }
        let _ = overflow;
        Value {
            shape,
            secret,
            tainted,
            ..Value::plain()
        }
    }
}
