use super::Rules;
use super::domain::{
    Bound, CheckKind, Interval, ResourceKind, ResourceState, SendObligation, State,
};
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
        if let ExprKind::Identifier(name) = &callee.kind
            && callee_id.and_then(|id| self.def_kind(id)) == Some(DefKind::BuiltinFunction)
        {
            let name = name.clone();
            return self.eval_builtin(expr, &name, args, state, overflow);
        }
        let callee_value = self.eval_expr(callee, state, overflow);
        self.consume_value(&callee_value, state, callee.span);
        let function_id = callee_id.filter(|id| self.def_kind(*id) == Some(DefKind::Function));
        let mut resource_result = function_id.is_some_and(|id| self.linearity.returns_fresh(id));
        for (position, arg) in args.iter().enumerate() {
            let value = self.eval_expr(arg, state, false);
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
            }
        }
        if state.lock_depth > 0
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
        let interval = matches!(ty, Ty::Int(_)).then(|| Interval::from_type(&ty));
        let mut result = Value {
            interval,
            ..Value::plain()
        };
        if resource_result {
            result.resource = Some(ResourceRef::Fresh(ResourceKind::Unknown));
        }
        result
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
        self.check_builtin_rules(name, args, &values, state, expr.span);
        self.release_resource(name, &values, state, expr.span);
        let ret_ty = self.expr_ty(expr);
        let mut result = Value::plain();
        if matches!(ret_ty, Ty::Int(_)) {
            result.interval = Some(Interval::from_type(&ret_ty));
        }
        if let Some(kind) = fresh_kind(name) {
            result.resource = Some(ResourceRef::Fresh(kind));
        }
        match name {
            "mem_alloc" | "mem_alloc_zeroed" => {
                result.unchecked = Some(CheckKind::AllocZero);
            }
            "file_open"
            | "net_tcp_listen"
            | "net_tcp_accept"
            | "net_tcp_connect"
            | "net_udp_bind"
            | "net_iocp_create"
            | "net_tcp_connect_timeout"
            | "io_uring_create" => {
                result.unchecked = Some(CheckKind::Status);
            }
            "net_send" | "net_udp_send_to" => {
                result.unchecked = Some(CheckKind::Status);
                result.send = Some(self.send_obligation(args, &values));
            }
            "net_iocp_wait" | "io_uring_wait" => {
                result.unchecked = Some(CheckKind::Status);
                result.wait_result = true;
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
        result
    }

    fn send_obligation(&self, args: &[Expr], values: &[Value]) -> SendObligation {
        let socket = args.first().and_then(|arg| self.root_var_def(arg));
        let buffer = args.get(1).and_then(|arg| self.root_var_def(arg));
        let expected_len = values
            .get(2)
            .and_then(|value| value.interval.as_ref())
            .and_then(|interval| interval.const_lo());
        SendObligation {
            socket,
            buffer,
            expected_len,
        }
    }

    fn release_resource(
        &mut self,
        name: &str,
        values: &[Value],
        state: &mut State,
        span: bpc_diagnostics::ByteSpan,
    ) {
        let kind = match name {
            "file_close" => ResourceKind::File,
            "net_close" | "io_uring_close" => ResourceKind::Socket,
            "mem_free" => ResourceKind::Memory,
            "thread_join" => ResourceKind::Task,
            _ => return,
        };
        let Some(value) = values.first() else {
            return;
        };
        let Some(ResourceRef::Owned(id)) = &value.resource else {
            return;
        };
        self.check_release_sends(name, *id, state, span);
        self.check_release_in_flight(name, *id, state, span);
        if matches!(
            state.resources.get(id),
            Some(ResourceState::Owned(found))
                if *found == kind || *found == ResourceKind::Unknown
        ) {
            state.resources.insert(*id, ResourceState::Released);
        }
    }

    fn eval_len(&self, arg: &Expr, state: &State) -> Value {
        let ty = self.expr_ty(arg);
        if let Ty::Array {
            length: Some(length),
            ..
        } = ty
        {
            return Value::int(Interval::constant(i128::from(length)));
        }
        if let Some(id) = self.root_var_def(arg) {
            if let Some(length) = state.slice_lens.get(&id) {
                return Value::int(Interval::constant(i128::from(*length)));
            }
            if matches!(ty, Ty::Array { length: None, .. }) {
                let origin = state.slice_origin.get(&id).copied().unwrap_or(id);
                return Value::int(Interval {
                    lo: Bound::Const(0),
                    hi: Bound::Len(origin, 0),
                });
            }
        }
        if let ExprKind::Array(elements) = &arg.kind
            && let Ok(length) = i128::try_from(elements.len())
        {
            return Value::int(Interval::constant(length));
        }
        Value::int(Interval {
            lo: Bound::Const(0),
            hi: Bound::PosInf,
        })
    }
}

fn size_arg(name: &str, index: usize) -> bool {
    match name {
        "mem_alloc" | "mem_alloc_zeroed" => index == 0,
        "mem_copy" | "mem_set" | "file_read" | "file_write" | "net_send" | "net_recv"
        | "net_udp_send_to" | "net_udp_recv_from" => index == 2,
        "io_uring_recv" | "io_uring_send" => index == 3,
        "mem_read_u8" | "mem_read_i64" | "mem_write_u8" | "mem_write_i64" => index == 1,
        _ => false,
    }
}

fn is_status_builtin(name: &str) -> bool {
    matches!(
        name,
        "file_read"
            | "file_write"
            | "file_close"
            | "file_size"
            | "file_remove"
            | "write_file"
            | "append_file"
            | "net_send"
            | "net_recv"
            | "net_close"
            | "net_udp_send_to"
            | "net_udp_recv_from"
            | "net_set_nonblocking"
            | "net_set_timeout"
            | "net_iocp_associate"
            | "net_iocp_recv"
            | "net_iocp_send"
            | "net_iocp_wait"
            | "io_uring_create"
            | "io_uring_recv"
            | "io_uring_send"
            | "io_uring_wait"
            | "io_uring_close"
            | "mem_copy"
            | "mem_set"
            | "mem_write_u8"
            | "mem_write_i64"
    )
}
