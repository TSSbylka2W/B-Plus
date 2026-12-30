use super::Rules;
use super::cond_util::constant_of;
use super::domain::{
    Interval, MAX_ALLOCATION_BYTES, MAX_NETWORK_BUFFER_BYTES, MAX_TIMEOUT_MS, State,
};
use super::expr::Value;
use super::net_inflight::{is_kernel_submit, timeout_arg};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::Expr;
use bpc_resolver::DefId;

pub fn is_net_wait(name: &str) -> bool {
    matches!(
        name,
        "net_tcp_connect"
            | "net_tcp_connect_timeout"
            | "net_tcp_accept"
            | "net_send"
            | "net_recv"
            | "net_udp_send_to"
            | "net_udp_recv_from"
            | "raw_net_recv"
            | "raw_net_send"
            | "af_xdp_recv"
            | "af_xdp_send"
            | "rio_recv"
            | "rio_send"
            | "net_iocp_recv"
            | "net_iocp_send"
            | "net_iocp_wait"
            | "io_uring_wait"
            | "rio_wait"
    )
}

fn is_socket_op(name: &str) -> bool {
    matches!(
        name,
        "net_tcp_accept" | "net_send" | "net_recv" | "net_udp_send_to" | "net_udp_recv_from"
    )
}

fn size_limit(name: &str) -> Option<i128> {
    match name {
        "mem_alloc" | "mem_alloc_zeroed" => Some(MAX_ALLOCATION_BYTES),
        "mem_copy" | "mem_set" | "net_send" | "net_recv" | "net_udp_send_to"
        | "net_udp_recv_from" | "raw_net_send" | "raw_net_recv" | "csprng_fill" | "af_xdp_recv"
        | "af_xdp_send" | "rio_recv" | "rio_send" | "io_uring_recv" | "io_uring_send" => {
            Some(MAX_NETWORK_BUFFER_BYTES)
        }
        _ => None,
    }
}

fn size_arg(name: &str) -> usize {
    match name {
        "mem_alloc" | "mem_alloc_zeroed" => 0,
        "csprng_fill" => 1,
        "io_uring_recv" | "io_uring_send" => 3,
        _ => 2,
    }
}

fn within_limit(value: &Value, limit: i128) -> bool {
    let Some(interval) = &value.interval else {
        return false;
    };
    let Some(hi) = interval.const_hi() else {
        return false;
    };
    hi <= limit
}

fn timeout_interval_valid(value: &Value) -> bool {
    let Some(interval) = &value.interval else {
        return false;
    };
    let (Some(lo), Some(hi)) = (interval.const_lo(), interval.const_hi()) else {
        return false;
    };
    lo >= 1 && hi <= MAX_TIMEOUT_MS
}

impl Rules<'_> {
    pub fn check_builtin_rules(
        &mut self,
        name: &str,
        args: &[Expr],
        values: &[Value],
        state: &mut State,
        span: ByteSpan,
    ) {
        self.check_in_flight_reuse(name, args, state, span);
        self.check_secret_wipe(name, args, values, state, span);
        self.check_secret_builtin(name, args, values, state, span);
        self.check_taint_builtin(name, args, values, state, span);
        self.check_thread_builtin(name, args, values, state, span);
        self.apply_mutex_builtin(name, args, state, span);
        if super::lifecycle::has_locks(state) && is_net_wait(name) {
            self.report(
                "E0418",
                "network wait is not allowed while a lock is held".to_owned(),
                span,
                "release the mutex with `mutex_unlock` before waiting on the network",
            );
        }
        if name == "net_tcp_connect" {
            self.report(
                "E0422",
                "network wait requires an explicit timeout".to_owned(),
                span,
                "use `net_tcp_connect_timeout(port, timeout_ms)` instead",
            );
        }
        if let Some(index) = timeout_arg(name) {
            let valid = values.get(index).is_some_and(timeout_interval_valid);
            if !valid {
                self.report(
                    "E0422",
                    "network timeout must be a positive bounded constant".to_owned(),
                    span,
                    "pass a timeout in milliseconds up to the hard limit",
                );
            }
        }
        if is_kernel_submit(name) {
            self.begin_in_flight(name, args, state, span);
        }
        if name == "net_tcp_connect_timeout" {
            let valid = values.get(1).is_some_and(timeout_interval_valid);
            if !valid {
                self.report(
                    "E0422",
                    "network timeout must be a positive bounded constant".to_owned(),
                    span,
                    "pass a timeout in milliseconds up to the hard limit",
                );
            }
        }
        if name == "net_set_timeout" {
            let valid = values.get(1).is_some_and(timeout_interval_valid);
            if !valid {
                self.report(
                    "E0422",
                    "network timeout must be a positive bounded constant".to_owned(),
                    span,
                    "pass a timeout in milliseconds up to the hard limit",
                );
            }
            if let Some(id) = args.first().and_then(|arg| self.root_var_def(arg)) {
                state.timeouts.insert(id);
            }
        }
        if let Some(limit) = size_limit(name) {
            let index = size_arg(name);
            let ok = values
                .get(index)
                .is_some_and(|value| within_limit(value, limit));
            if !ok {
                let detail = if matches!(name, "mem_alloc" | "mem_alloc_zeroed") {
                    format!("allocation size is not provably within the {limit}-byte hard limit")
                } else {
                    format!("buffer length is not provably within the {limit}-byte hard limit")
                };
                self.report(
                    "E0421",
                    detail,
                    span,
                    "guard the size with a constant upper bound before the call",
                );
            }
        }
        if is_socket_op(name) {
            let configured = args
                .first()
                .and_then(|arg| self.root_var_def(arg))
                .is_some_and(|id| state.timeouts.contains(&id));
            if !configured {
                self.report(
                    "E0422",
                    "network call has no timeout configured for this socket".to_owned(),
                    span,
                    "call `net_set_timeout(fd, timeout_ms)` on every path before waiting",
                );
            }
        }
    }

    pub fn resolve_send_comparison(
        &self,
        expr: &Expr,
        other_expr: &Expr,
        other: Option<&Interval>,
        op: bpc_parser::ast::BinaryOp,
        state: &mut State,
    ) {
        if op != bpc_parser::ast::BinaryOp::Equal {
            return;
        }
        let Some(id) = self.var_def_peeled(expr) else {
            return;
        };
        let Some(obligation) = state.pending_sends.get(&id) else {
            return;
        };
        let expected_const = obligation
            .expected_len
            .is_some_and(|length| other.and_then(constant_of) == Some(length));
        let expected_var = obligation.expected_var.is_some()
            && self.var_def_peeled(other_expr) == obligation.expected_var;
        if expected_const || expected_var {
            state.pending_sends.remove(&id);
        }
    }

    pub fn check_release_sends(
        &mut self,
        name: &str,
        released: DefId,
        state: &mut State,
        span: ByteSpan,
    ) {
        let closes_socket = matches!(
            name,
            "net_close" | "raw_net_close" | "af_xdp_close" | "rio_close"
        );
        let frees_memory = matches!(name, "mem_free" | "mem_free_secret");
        let abandoned = state.pending_sends.values().any(|obligation| {
            (closes_socket && obligation.socket == Some(released))
                || (frees_memory && obligation.buffer == Some(released))
        });
        if abandoned {
            self.report(
                "E0419",
                "send obligation is abandoned before it is complete".to_owned(),
                span,
                "complete or explicitly handle the send before releasing its socket or buffer",
            );
        }
        state.pending_sends.retain(|_, obligation| {
            obligation.socket != Some(released) && obligation.buffer != Some(released)
        });
    }
}
