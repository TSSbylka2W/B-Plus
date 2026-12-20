use super::Rules;
use super::cond_util::constant_of;
use super::domain::{InFlightOp, Interval, PendingWait, State};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{BinaryOp, Expr};
use bpc_resolver::DefId;

pub(super) fn is_kernel_submit(name: &str) -> bool {
    matches!(
        name,
        "net_iocp_recv"
            | "net_iocp_send"
            | "io_uring_recv"
            | "io_uring_send"
            | "rio_recv"
            | "rio_send"
    )
}

pub(super) fn is_kernel_wait(name: &str) -> bool {
    matches!(name, "net_iocp_wait" | "io_uring_wait" | "rio_wait")
}

fn buffer_arg(name: &str) -> usize {
    if name.starts_with("io_uring") { 2 } else { 1 }
}

pub(super) fn timeout_arg(name: &str) -> Option<usize> {
    match name {
        "net_iocp_wait" => Some(2),
        "io_uring_wait" | "rio_wait" => Some(1),
        "raw_net_recv" | "raw_net_send" | "af_xdp_recv" | "af_xdp_send" | "rio_recv"
        | "rio_send" => Some(3),
        _ => None,
    }
}

fn wait_name(operation: &str) -> &'static str {
    if operation.starts_with("io_uring") {
        "io_uring_wait"
    } else if operation.starts_with("rio") {
        "rio_wait"
    } else {
        "net_iocp_wait"
    }
}

fn kind_matches(operation: &str, target: &PendingWait) -> bool {
    if target.uring {
        operation.starts_with("io_uring")
    } else if target.rio {
        operation.starts_with("rio")
    } else {
        !operation.starts_with("io_uring") && !operation.starts_with("rio")
    }
}

pub(super) fn has_handle(op: &InFlightOp, id: DefId) -> bool {
    op.socket == Some(id) || op.fd == Some(id)
}

fn complete_one(state: &mut State, target: &PendingWait) {
    let candidate = state
        .in_flight
        .iter()
        .filter(|(_, op)| {
            kind_matches(&op.operation, target)
                && target.handle.is_none_or(|handle| op.socket == Some(handle))
        })
        .min_by_key(|(_, op)| op.sequence)
        .map(|(buffer, _)| *buffer);
    if let Some(buffer) = candidate {
        state.in_flight.remove(&buffer);
    }
}

impl Rules<'_> {
    pub(super) fn begin_in_flight(
        &mut self,
        name: &str,
        args: &[Expr],
        state: &mut State,
        span: ByteSpan,
    ) {
        let buffer_index = buffer_arg(name);
        let Some(buffer) = args
            .get(buffer_index)
            .and_then(|arg| self.root_var_def(arg))
        else {
            self.report(
                "E0423",
                "asynchronous kernel operation requires a trackable buffer variable".to_owned(),
                span,
                "pass a named buffer variable so its lifetime can be proven until completion",
            );
            return;
        };
        if let Some(previous) = state.in_flight.get(&buffer) {
            let previous_name = self.def_name(previous.buffer);
            let wait = wait_name(&previous.operation);
            self.report(
                "E0423",
                format!(
                    "buffer `{previous_name}` is still in flight in `{}`",
                    previous.operation
                ),
                span,
                &format!(
                    "wait for the completion with `{wait}` before submitting another operation on the same buffer"
                ),
            );
            return;
        }
        let socket = args.first().and_then(|arg| self.root_var_def(arg));
        let fd = if name.starts_with("io_uring") {
            args.get(1).and_then(|arg| self.root_var_def(arg))
        } else {
            None
        };
        let sequence = state
            .in_flight
            .values()
            .map(|op| op.sequence)
            .max()
            .unwrap_or(0)
            + 1;
        state.in_flight.insert(
            buffer,
            InFlightOp {
                socket,
                fd,
                buffer,
                operation: name.to_owned(),
                sequence,
            },
        );
    }

    pub(super) fn check_in_flight_reuse(
        &mut self,
        name: &str,
        args: &[Expr],
        state: &State,
        span: ByteSpan,
    ) {
        if state.in_flight.is_empty()
            || is_kernel_submit(name)
            || is_kernel_wait(name)
            || matches!(
                name,
                "mem_free"
                    | "mem_free_secret"
                    | "net_close"
                    | "raw_net_close"
                    | "af_xdp_close"
                    | "rio_close"
                    | "io_uring_close"
            )
        {
            return;
        }
        for arg in args {
            let Some(id) = self.root_var_def(arg) else {
                continue;
            };
            for operation in state.in_flight.values() {
                if id == operation.buffer {
                    let buffer_name = self.def_name(operation.buffer);
                    let operation_name = operation.operation.clone();
                    self.report(
                        "E0428",
                        format!(
                            "buffer `{buffer_name}` is accessed in `{name}` while in flight in `{operation_name}`"
                        ),
                        span,
                        &format!(
                            "wait for completion with `{}` before touching the buffer",
                            wait_name(&operation_name)
                        ),
                    );
                    return;
                }
                if has_handle(operation, id) {
                    let operation_name = operation.operation.clone();
                    self.report(
                        "E0428",
                        format!(
                            "kernel handle of `{operation_name}` is reused in `{name}` while the operation is in flight"
                        ),
                        span,
                        &format!(
                            "wait for completion with `{}` before reusing the handle",
                            wait_name(&operation_name)
                        ),
                    );
                    return;
                }
            }
        }
    }

    pub fn resolve_wait_comparison(
        &self,
        expr: &Expr,
        other: Option<&Interval>,
        op: BinaryOp,
        state: &mut State,
    ) {
        let Some(id) = self.var_def_peeled(expr) else {
            return;
        };
        let Some(value) = other.and_then(constant_of) else {
            return;
        };
        let Some(target) = state.pending_waits.get(&id).cloned() else {
            return;
        };
        let matched = match op {
            BinaryOp::Equal => value == 1,
            BinaryOp::NotEqual => value == 0,
            _ => false,
        };
        if matched {
            state.pending_waits.remove(&id);
            complete_one(state, &target);
        }
    }

    pub fn check_release_in_flight(
        &mut self,
        name: &str,
        released: DefId,
        state: &mut State,
        span: ByteSpan,
    ) {
        let frees_buffer = matches!(name, "mem_free" | "mem_free_secret");
        let closes_kernel = matches!(
            name,
            "net_close" | "raw_net_close" | "af_xdp_close" | "rio_close" | "io_uring_close"
        );
        let matching: Vec<(DefId, InFlightOp)> = state
            .in_flight
            .iter()
            .filter(|(_, operation)| {
                (frees_buffer && operation.buffer == released)
                    || (closes_kernel && has_handle(operation, released))
            })
            .map(|(buffer, operation)| (*buffer, operation.clone()))
            .collect();
        for (buffer, operation) in matching {
            let buffer_name = self.def_name(operation.buffer);
            let operation_name = operation.operation;
            let wait = wait_name(&operation_name);
            self.report(
                "E0423",
                format!("buffer `{buffer_name}` is still in flight in `{operation_name}`"),
                span,
                &format!(
                    "prove completion with `{wait}` before freeing the buffer or closing the socket"
                ),
            );
            state.in_flight.remove(&buffer);
        }
    }
}
