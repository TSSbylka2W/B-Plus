use super::capabilities::Capability;
use super::capabilities_walk::CapabilityScanner;
use bpc_parser::ast::Expr;
use bpc_resolver::DefId;

impl CapabilityScanner<'_> {
    pub(super) fn check_builtin_call(&mut self, expr: &Expr, name: &str) {
        if matches!(name, "dll_open" | "dll_sym" | "c_call") {
            self.issue(
                "E0450",
                format!("native FFI builtin `{name}` is forbidden in B-Plus code"),
                expr.span,
                "remove the FFI call; use checked syscalls, files, sockets, or built-in drivers instead",
            );
            return;
        }
        if Capability::from_constructor(name).is_some() {
            if !self.trusted {
                self.issue(
                    "E0431",
                    format!("capability constructor `{name}` is only allowed in a trusted entry root"),
                    expr.span,
                    "call `cap_*()` from main, entry, state, pipeline, fire, or a global initializer",
                );
            }
            return;
        }
        if let Some(cap) = Capability::from_effect(name)
            && !self.trusted
            && !self.available.contains(&cap)
        {
            let help = format!(
                "add a `{}` capability parameter or declare `needs {}` on the function",
                cap.label(),
                cap.label()
            );
            self.issue(
                "E0430",
                format!(
                    "{} requires `{}` capability",
                    cap.effect_label(),
                    cap.label()
                ),
                expr.span,
                &help,
            );
            return;
        }
        if matches!(
            name,
            "net_tcp_connect" | "net_tcp_connect_timeout" | "net_udp_send_to"
        ) && !self.trusted
            && !self.available.contains(&Capability::NetLocal)
        {
            self.issue(
                "E0463",
                "outbound connection to a local or private endpoint requires `NetLocal` capability"
                    .to_owned(),
                expr.span,
                "add a `NetLocal` capability parameter or declare `needs NetLocal`; public-only clients must not pass local ranges",
            );
        }
    }

    pub(super) fn check_user_call(&mut self, expr: &Expr, function_id: DefId, args: &[Expr]) {
        if !self.trusted {
            for cap in self.info.required_caps(function_id) {
                if !self.available.contains(&cap) {
                    let help = format!(
                        "declare `needs {}` on this function or add a `{}` capability parameter",
                        cap.label(),
                        cap.label()
                    );
                    self.issue(
                        "E0430",
                        format!("call requires `{}` capability", cap.label()),
                        expr.span,
                        &help,
                    );
                }
            }
        }
        for (position, arg) in args.iter().enumerate() {
            if let Some(expected) = self.info.param_cap(function_id, position)
                && self.expr_cap(arg) != Some(expected)
            {
                self.issue(
                    "E0430",
                    format!(
                        "capability parameter requires a `{}` capability value",
                        expected.label()
                    ),
                    arg.span,
                    "pass a capability parameter or `cap_*()` from the entry root",
                );
            }
        }
    }
}
