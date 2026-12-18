use super::Rules;
use super::cond_util::constant_of;
use super::domain::{InFlightOp, Interval, State};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{BinaryOp, Expr};
use bpc_resolver::DefId;

pub(super) fn is_kernel_submit(name: &str) -> bool {
    matches!(
        name,
        "net_iocp_recv" | "net_iocp_send" | "io_uring_recv" | "io_uring_send"
    )
}

pub(super) fn is_kernel_wait(name: &str) -> bool {
    matches!(name, "net_iocp_wait" | "io_uring_wait")
}

fn buffer_arg(name: &str) -> usize {
    if name.starts_with("io_uring") { 2 } else { 1 }
}

pub(super) fn timeout_arg(name: &str) -> Option<usize> {
    match name {
        "net_iocp_wait" => Some(2),
        "io_uring_wait" => Some(1),
        _ => None,
    }
}

fn wait_name(operation: &str) -> &'static str {
    if operation.starts_with("io_uring") {
        "io_uring_wait"
    } else {
        "net_iocp_wait"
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
        if let Some(previous) = &state.in_flight {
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
                    "wait for the completion with `{wait}` and prove it finished before reusing the kernel"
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
        state.in_flight = Some(InFlightOp {
            socket,
            fd,
            buffer,
            operation: name.to_owned(),
        });
    }

    pub(super) fn check_in_flight_reuse(
        &mut self,
        name: &str,
        args: &[Expr],
        state: &State,
        span: ByteSpan,
    ) {
        let Some(operation) = &state.in_flight else {
            return;
        };
        if is_kernel_submit(name)
            || is_kernel_wait(name)
            || matches!(
                name,
                "mem_free" | "mem_free_secret" | "net_close" | "io_uring_close"
            )
        {
            return;
        }
        let buffer_name = self.def_name(operation.buffer);
        let operation_name = operation.operation.clone();
        for arg in args {
            let Some(id) = self.root_var_def(arg) else {
                continue;
            };
            if id == operation.buffer {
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
            if operation.socket == Some(id) || operation.fd == Some(id) {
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
        if !state.pending_waits.contains(&id) {
            return;
        }
        let matched = match op {
            BinaryOp::Equal => value == 1,
            BinaryOp::NotEqual => value == 0,
            _ => false,
        };
        if matched {
            state.pending_waits.remove(&id);
            state.in_flight = None;
        }
    }

    pub fn check_release_in_flight(
        &mut self,
        name: &str,
        released: DefId,
        state: &mut State,
        span: ByteSpan,
    ) {
        let Some(operation) = &state.in_flight else {
            return;
        };
        let frees_buffer =
            matches!(name, "mem_free" | "mem_free_secret") && operation.buffer == released;
        let closes_kernel = matches!(name, "net_close" | "io_uring_close")
            && (operation.socket == Some(released) || operation.fd == Some(released));
        if !frees_buffer && !closes_kernel {
            return;
        }
        let buffer = self.def_name(operation.buffer);
        let operation_name = operation.operation.clone();
        let wait = wait_name(&operation_name);
        self.report(
            "E0423",
            format!("buffer `{buffer}` is still in flight in `{operation_name}`"),
            span,
            &format!(
                "prove completion with `{wait}` before freeing the buffer or closing the socket"
            ),
        );
        state.in_flight = None;
    }
}
