use super::Rules;
use super::calls_meta::{is_status_builtin, size_arg};
use super::domain::{Bound, CheckKind, Interval, ResourceKind, ResourceState, State};
use super::expr::{ResourceRef, Value};
use super::linearity::{fresh_kind, is_release_builtin};
use bpc_parser::ast::{Expr, ExprKind};
use bpc_resolver::DefKind;
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub fn eval_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[Expr],
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let callee_id = self.index.ref_at(callee.span);
        if let ExprKind::Member { object, name } = &callee.kind
            && matches!(
                name.as_str(),
                "unwrap" | "expect" | "panic" | "unwrap_unchecked"
            )
        {
            return self.eval_abort_method(expr, object, args, state, overflow);
        }
        if let ExprKind::Identifier(name) = &callee.kind
            && callee_id.and_then(|id| self.def_kind(id)) == Some(DefKind::BuiltinFunction)
        {
            let name = name.clone();
            return self.eval_builtin(expr, &name, args, state, overflow);
        }
        let callee_value = self.eval_expr(callee, state, overflow);
        self.consume_value(&callee_value, state, callee.span);
        let function_id = callee_id.filter(|id| self.def_kind(*id) == Some(DefKind::Function));
        let (param_ranges, return_range) = function_id
            .and_then(|id| self.function_ranges(id))
            .unwrap_or_default();
        let mut resource_result = function_id.is_some_and(|id| self.linearity.returns_fresh(id));
        if let Some(id) = function_id {
            self.check_total_callee(id, callee.span);
        }
        let mut call_tainted = false;
        let mut call_secret = false;
        for (position, arg) in args.iter().enumerate() {
            let value = self.eval_expr(arg, state, false);
            call_tainted |= self.arg_is_tainted(Some(arg), Some(&value), state);
            call_secret |= self.arg_is_secret(Some(arg), Some(&value), state);
            if let Some(Some(range)) = param_ranges.get(position) {
                self.check_range_value(value.interval.as_ref(), range, arg.span, "argument");
            }
            let takes_resource =
                function_id.is_some_and(|id| self.linearity.accepts_resource(id, position));
            if value.resource.is_some() && !takes_resource {
                self.report(
                    "E0429",
                    "resource is passed to a parameter that does not take ownership".to_owned(),
                    arg.span,
                    "pass the resource only to a parameter that releases or returns it",
                );
            }
            if takes_resource
                && value.resource.is_some()
                && function_id.is_some_and(|id| self.linearity.returns_param(id, position))
            {
                resource_result = true;
            }
            self.consume_value_allowing_resource(&value, state, arg.span, true);
            if takes_resource
                && let Some(ResourceRef::Owned(id)) = value.resource
                && !self.is_global(id)
                && matches!(state.resources.get(&id), Some(ResourceState::Owned(_)))
            {
                state.resources.insert(id, ResourceState::Moved);
                state.alloc_sizes.remove(&id);
            }
        }
        self.report_taint_sink(callee, call_tainted, expr.span);
        if super::lifecycle::has_locks(state)
            && let Some(target) = callee_id
            && self.index.net_waiters.contains(&target)
        {
            self.report(
                "E0418",
                "network wait is not allowed while a lock is held".to_owned(),
                callee.span,
                "release the mutex with `mutex_unlock` before waiting on the network",
            );
        }
        let ty = self.expr_ty(expr);
        let interval =
            return_range.or_else(|| matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty)));
        let float_interval = ty
            .is_float()
            .then(|| super::float_domain::FloatInterval::from_type(&ty));
        let mut result = Value {
            interval,
            float_interval,
            shape: match ty {
                Ty::Array { .. } | Ty::Named(_) => Some(super::domain::InitState::All),
                _ => None,
            },
            ..Value::plain()
        };
        if resource_result {
            result.resource = Some(ResourceRef::Fresh(ResourceKind::Unknown));
        }
        let sanitizer =
            matches!(&callee.kind, ExprKind::Identifier(name) if name.starts_with("sanitize_"));
        if call_tainted && !sanitizer {
            result.tainted = true;
        }
        if call_secret {
            result.secret = true;
        }
        result
    }

    fn eval_abort_method(
        &mut self,
        expr: &Expr,
        object: &Expr,
        args: &[Expr],
        state: &mut State,
        overflow: bool,
    ) -> Value {
        let object_value = self.eval_expr(object, state, overflow);
        self.consume_value(&object_value, state, object.span);
        for arg in args {
            let value = self.eval_expr(arg, state, false);
            self.consume_value(&value, state, arg.span);
        }
        let ty = self.expr_ty(expr);
        let interval = matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty));
        let float_interval = ty
            .is_float()
            .then(|| super::float_domain::FloatInterval::from_type(&ty));
        Value {
            interval,
            float_interval,
            secret: object_value.secret,
            ..Value::plain()
        }
    }

    fn eval_builtin(
        &mut self,
        expr: &Expr,
        name: &str,
        args: &[Expr],
        state: &mut State,
        overflow: bool,
    ) -> Value {
        self.check_abort_builtin(name, expr.span);
        if name == "len" {
            if let Some(arg) = args.first() {
                return self.eval_len(arg, state);
            }
            return Value::int(Interval::from_type(&Ty::Int(bpc_typecheck::IntKind::I64)));
        }
        let mut values = Vec::with_capacity(args.len());
        for (index, arg) in args.iter().enumerate() {
            let arg_overflow = overflow || size_arg(name, index);
            let value = self.eval_expr(arg, state, arg_overflow);
            let release_arg = is_release_builtin(name) && index == 0;
            self.consume_value_allowing_resource(&value, state, arg.span, release_arg);
            values.push(value);
        }
        self.check_pointer_races(name, &values, state, expr.span);
        self.check_builtin_rules(name, args, &values, state, expr.span);
        self.release_resource(name, &values, state, expr.span);
        let ret_ty = self.expr_ty(expr);
        let mut result = Value::plain();
        if matches!(ret_ty, Ty::Int(_)) {
            result.interval = Some(Interval::from_type(&ret_ty));
        }
        if ret_ty.is_float() {
            result.float_interval = Some(super::float_domain::FloatInterval::from_type(&ret_ty));
        }
        if let Some(kind) = fresh_kind(name) {
            result.resource = Some(ResourceRef::Fresh(kind));
        }
        if name == "thread_spawn" {
            result.thread_token = Some(expr.span.start());
        }
        self.apply_builtin_result(name, args, &values, state, &mut result);
        result
    }

    fn apply_builtin_result(
        &self,
        name: &str,
        args: &[Expr],
        values: &[Value],
        state: &State,
        result: &mut Value,
    ) {
        match name {
            "mem_alloc" | "mem_alloc_zeroed" => {
                result.unchecked = Some(CheckKind::AllocZero);
                result.alloc_size = values.first().and_then(|value| value.interval.clone());
            }
            "file_open"
            | "net_tcp_listen"
            | "net_tcp_accept"
            | "net_tcp_connect"
            | "net_udp_bind"
            | "net_iocp_create"
            | "net_tcp_connect_timeout"
            | "io_uring_create"
            | "raw_net_open"
            | "af_xdp_open"
            | "rio_open" => {
                result.unchecked = Some(CheckKind::Status);
            }
            "net_send" | "net_udp_send_to" | "raw_net_send" | "af_xdp_send" | "rio_send" => {
                result.unchecked = Some(CheckKind::Status);
                result.send = Some(self.send_obligation(args, values));
            }
            "net_iocp_wait" | "io_uring_wait" | "rio_wait" => {
                result.unchecked = Some(CheckKind::Status);
                result.wait_target = Some(super::domain::PendingWait {
                    handle: args.first().and_then(|arg| self.root_var_def(arg)),
                    uring: name == "io_uring_wait",
                    rio: name == "rio_wait",
                });
            }
            "strlen" => {
                result.interval = Some(Interval {
                    lo: Bound::Const(0),
                    hi: Bound::Const(i128::from(i64::MAX) - 1),
                });
            }
            "net_local_port" => {
                result.interval = Some(Interval {
                    lo: Bound::Const(0),
                    hi: Bound::Const(65_535),
                });
            }
            "net_recv" | "net_udp_recv_from" | "raw_net_recv" | "af_xdp_recv" | "rio_recv" => {
                let upper = values
                    .get(2)
                    .and_then(|value| value.interval.as_ref())
                    .and_then(Interval::const_lo)
                    .map_or(Bound::PosInf, Bound::Const);
                result.interval = Some(Interval {
                    lo: Bound::Const(0),
                    hi: upper,
                });
            }
            "io_uring_recv" => {
                let upper = values
                    .get(3)
                    .and_then(|value| value.interval.as_ref())
                    .and_then(Interval::const_lo)
                    .map_or(Bound::PosInf, Bound::Const);
                result.interval = Some(Interval {
                    lo: Bound::Const(0),
                    hi: upper,
                });
            }
            "mem_read_u8" => {
                result.interval = Some(Interval {
                    lo: Bound::Const(0),
                    hi: Bound::Const(255),
                });
            }
            "abs_i64" => {
                result.interval = Some(Interval {
                    lo: Bound::Const(0),
                    hi: Bound::PosInf,
                });
            }
            _ => {
                if is_status_builtin(name) {
                    result.unchecked = Some(CheckKind::Status);
                }
            }
        }
        if matches!(name, "mem_read_u8" | "mem_read_i64") {
            result.secret = self.arg_is_secret(args.first(), values.first(), state);
            result.tainted = self.arg_is_tainted(args.first(), values.first(), state);
        }
        if matches!(name, "i64_to_string" | "str_concat") {
            result.secret = values.iter().any(|value| value.secret);
            result.tainted = values.iter().any(|value| value.tainted);
        }
        if matches!(name, "sanitize_string" | "sanitize_i64") {
            result.tainted = false;
        }
    }
}
