use super::Rules;
use super::domain::{Bound, Interval, ResourceKind, ResourceState, SendObligation, State};
use super::expr::{ResourceRef, Value};
use bpc_parser::ast::{Expr, ExprKind};
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub(super) fn send_obligation(&self, args: &[Expr], values: &[Value]) -> SendObligation {
        let socket = args.first().and_then(|arg| self.root_var_def(arg));
        let buffer = args.get(1).and_then(|arg| self.root_var_def(arg));
        let expected_len = values
            .get(2)
            .and_then(|value| value.interval.as_ref())
            .and_then(|interval| interval.const_lo());
        let expected_var = args.get(2).and_then(|arg| self.root_var_def(arg));
        SendObligation {
            socket,
            buffer,
            expected_len,
            expected_var,
        }
    }

    pub(super) fn release_resource(
        &mut self,
        name: &str,
        values: &[Value],
        state: &mut State,
        span: bpc_diagnostics::ByteSpan,
    ) {
        let kind = match name {
            "file_close" => ResourceKind::File,
            "net_close" | "raw_net_close" | "af_xdp_close" | "rio_close" | "io_uring_close" => {
                ResourceKind::Socket
            }
            "mem_free" | "mem_free_secret" => ResourceKind::Memory,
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
            state.alloc_sizes.remove(id);
        }
    }

    pub(super) fn eval_len(&self, arg: &Expr, state: &State) -> Value {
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
        if let ExprKind::ArrayRepeat { count, .. } = &arg.kind {
            return Value::int(Interval::constant(i128::from(*count)));
        }
        Value::int(Interval {
            lo: Bound::Const(0),
            hi: Bound::PosInf,
        })
    }
}
