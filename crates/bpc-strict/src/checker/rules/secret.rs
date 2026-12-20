use super::Rules;
use super::domain::{Interval, MAX_ALLOCATION_BYTES, State};
use super::expr::Value;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind};
use bpc_resolver::DefId;

impl Rules<'_> {
    pub(super) fn pointer_root(&self, expr: &Expr) -> Option<DefId> {
        match &expr.kind {
            ExprKind::Cast { operand, .. } | ExprKind::Try(operand) => self.pointer_root(operand),
            _ => self.root_var_def(expr),
        }
    }

    pub(super) fn is_secret_alloc(state: &State, id: DefId) -> bool {
        let root = state.alloc_roots.get(&id).copied().unwrap_or(id);
        state.secret_allocs.contains(&root)
    }

    pub(super) fn secret_buffer_arg(&self, expr: &Expr, state: &State) -> bool {
        self.pointer_root(expr)
            .is_some_and(|id| Self::is_secret_alloc(state, id))
    }

    pub(super) fn arg_is_secret(
        &self,
        arg: Option<&Expr>,
        value: Option<&Value>,
        state: &State,
    ) -> bool {
        value.is_some_and(|value| value.secret)
            || arg.is_some_and(|arg| self.secret_buffer_arg(arg, state))
    }

    pub(super) fn report_secret_use(&mut self, span: ByteSpan, what: &str) {
        self.report(
            "E0434",
            format!("{what} of secret data is not allowed"),
            span,
            "use `secret_eq_ct`, `mem_eq_secret`, or `constant_time_equal` for secret comparisons and keep secret values out of branches",
        );
        self.report(
            "E0464",
            format!("secret-dependent {what} leaks timing information"),
            span,
            "route secret checks through `secret_eq_ct` or `mem_eq_secret` instead of branches or ordinary comparisons",
        );
    }

    pub(super) fn check_secret_builtin(
        &mut self,
        name: &str,
        args: &[Expr],
        values: &[Value],
        state: &mut State,
        span: ByteSpan,
    ) {
        match name {
            "mem_mark_secret" => {
                if let Some(root) = args.first().and_then(|arg| self.pointer_root(arg)) {
                    let alloc = state.alloc_roots.get(&root).copied().unwrap_or(root);
                    state.secret_allocs.insert(alloc);
                }
            }
            "mem_free" => self.check_secret_free(args, state, span),
            "print" | "print_i64" | "print_bool" => {
                self.check_secret_print(name, args, values, state, span);
            }
            "strcmp" => {
                let secret = args
                    .iter()
                    .enumerate()
                    .any(|(index, arg)| self.arg_is_secret(Some(arg), values.get(index), state));
                if secret {
                    self.report_secret_use(span, "text comparison");
                }
            }
            "mem_copy" => {
                let source_secret = self.arg_is_secret(args.get(1), values.get(1), state);
                if source_secret
                    && let Some(root) = args.first().and_then(|arg| self.pointer_root(arg))
                {
                    let alloc = state.alloc_roots.get(&root).copied().unwrap_or(root);
                    state.secret_allocs.insert(alloc);
                }
            }
            "net_send" | "net_udp_send_to" | "raw_net_send" | "io_uring_send" | "net_iocp_send"
            | "af_xdp_send" | "rio_send" => {
                let leaks = args
                    .iter()
                    .enumerate()
                    .any(|(index, arg)| self.arg_is_secret(Some(arg), values.get(index), state));
                if leaks {
                    self.report(
                        "E0461",
                        "secret data cannot be sent over the network".to_owned(),
                        span,
                        "encrypt secret material first and send only the ciphertext, or keep it local",
                    );
                }
            }
            _ => {}
        }
    }

    fn check_secret_free(&mut self, args: &[Expr], state: &State, span: ByteSpan) {
        let Some(root) = args.first().and_then(|arg| self.pointer_root(arg)) else {
            return;
        };
        if !Self::is_secret_alloc(state, root) {
            return;
        }
        let name = self.def_name(root);
        self.report(
            "E0432",
            format!("secret buffer `{name}` cannot be released with `mem_free`"),
            span,
            "wipe the secret buffer with `mem_free_secret(ptr, len)` instead",
        );
    }

    fn check_secret_print(
        &mut self,
        name: &str,
        args: &[Expr],
        values: &[Value],
        state: &State,
        span: ByteSpan,
    ) {
        let buffer = name == "print"
            && args
                .first()
                .is_some_and(|arg| self.secret_buffer_arg(arg, state));
        let value = values.first().is_some_and(|value| value.secret);
        if buffer || value {
            self.report(
                "E0433",
                "secret data cannot be printed or written to output".to_owned(),
                span,
                "keep secret material out of logs and console output",
            );
        }
    }

    pub(super) fn check_secret_wipe(
        &mut self,
        name: &str,
        args: &[Expr],
        values: &[Value],
        state: &State,
        span: ByteSpan,
    ) {
        if name != "mem_free_secret" {
            return;
        }
        let help = "allocate the buffer with a constant size and wipe exactly that many bytes";
        let Some(len) = values.get(1).and_then(|value| value.interval.as_ref()) else {
            self.report(
                "E0421",
                "secret wipe length is not a bounded constant".to_owned(),
                span,
                help,
            );
            return;
        };
        let (Some(low), Some(high)) = (len.const_lo(), len.const_hi()) else {
            self.report(
                "E0421",
                "secret wipe length is not a bounded constant".to_owned(),
                span,
                help,
            );
            return;
        };
        if low < 0 || high > MAX_ALLOCATION_BYTES {
            self.report(
                "E0421",
                format!("secret wipe length is outside the 0..{MAX_ALLOCATION_BYTES} hard limit"),
                span,
                help,
            );
            return;
        }
        let Some(pointer) = args.first().and_then(|arg| self.root_var_def(arg)) else {
            self.report(
                "E0421",
                "secret wipe requires a trackable buffer variable".to_owned(),
                span,
                help,
            );
            return;
        };
        let Some(size) = state.alloc_sizes.get(&pointer) else {
            self.report(
                "E0421",
                "allocation size of the secret buffer is not tracked".to_owned(),
                span,
                help,
            );
            return;
        };
        let Some(exact) = exact_size(size) else {
            self.report(
                "E0421",
                "allocation size of the secret buffer is not a constant".to_owned(),
                span,
                help,
            );
            return;
        };
        if low != exact || high != exact {
            self.report(
                "E0421",
                format!("secret wipe length does not match the {exact}-byte allocation"),
                span,
                help,
            );
        }
    }
}

fn exact_size(size: &Interval) -> Option<i128> {
    let low = size.const_lo()?;
    let high = size.const_hi()?;
    (low == high).then_some(low)
}
