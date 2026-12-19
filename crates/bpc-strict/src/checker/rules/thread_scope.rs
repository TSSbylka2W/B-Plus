use super::Rules;
use super::domain::State;
use super::expr::Value;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, UnaryOp};
use bpc_resolver::{DefId, DefKind};
use bpc_typecheck::Ty;

fn non_send_reason(ty: &Ty) -> Option<&'static str> {
    match ty {
        Ty::Ptr(_) => Some("raw pointers are neither `Send` nor `Sync`"),
        Ty::MutRef(_) => Some("mutable references are not `Send`"),
        Ty::Ref(inner) => non_sync_reason(inner),
        Ty::Array { element, .. } => non_send_reason(element),
        Ty::Fn { params, ret } => params
            .iter()
            .find_map(non_send_reason)
            .or_else(|| non_send_reason(ret)),
        _ => None,
    }
}

fn non_sync_reason(ty: &Ty) -> Option<&'static str> {
    match ty {
        Ty::Ptr(_) => Some("shared references to raw pointers are not `Sync`"),
        Ty::MutRef(_) => Some("shared references to mutable references are not `Sync`"),
        Ty::Ref(inner) => non_sync_reason(inner),
        Ty::Array { element, .. } => non_sync_reason(element),
        _ => None,
    }
}

impl Rules<'_> {
    pub(super) fn check_thread_builtin(
        &mut self,
        name: &str,
        args: &[Expr],
        values: &[Value],
        state: &mut State,
        span: ByteSpan,
    ) {
        if name == "thread_spawn" {
            self.register_thread_spawn(args, values, state, span);
        }
        if name == "thread_join" {
            let Some(id) = args.first().and_then(|arg| self.root_var_def(arg)) else {
                return;
            };
            if let Some(token) = state.task_tokens.remove(&id) {
                state.thread_borrows.remove(&token);
            }
        }
    }

    fn register_thread_spawn(
        &mut self,
        args: &[Expr],
        values: &[Value],
        state: &mut State,
        span: ByteSpan,
    ) {
        self.check_spawn_send(args, values, span);
        let Some(arg) = args.get(1) else {
            return;
        };
        let Some((target, ref_mutable)) = values.get(1).and_then(|value| value.ref_target) else {
            return;
        };
        let writes = args
            .first()
            .is_some_and(|callee| super::thread_scan::thread_writes_param(callee, self.program));
        let exclusive = ref_mutable || matches!(self.expr_ty(arg), Ty::MutRef(_)) || writes;
        if !matches!(
            self.def_kind(target),
            Some(DefKind::Local | DefKind::Parameter)
        ) {
            let name = self.def_name(target);
            self.report(
                "E0435",
                format!("thread cannot borrow `{name}` because it is not a local variable"),
                span,
                "borrow a local variable declared in the spawning function",
            );
            return;
        }
        let conflict = state
            .thread_borrows
            .values()
            .any(|(other, other_exclusive)| *other == target && (exclusive || *other_exclusive));
        if conflict {
            let name = self.def_name(target);
            self.report(
                "E0435",
                format!(
                    "conflicting concurrent access to `{name}`: another thread still borrows it"
                ),
                span,
                "join the first thread with thread_join before spawning another thread on it",
            );
            return;
        }
        state
            .thread_borrows
            .insert(span.start(), (target, exclusive));
    }

    fn check_spawn_send(&mut self, args: &[Expr], values: &[Value], span: ByteSpan) {
        if values.get(1).is_some_and(|value| value.secret) {
            self.report(
                "E0436",
                "secret value is not `Send` and cannot cross a thread boundary".to_owned(),
                span,
                "keep secret data inside the spawning thread or pass only public values",
            );
            return;
        }
        let Some(arg) = args.get(1) else {
            return;
        };
        let ty = self.expr_ty(arg);
        if let Some(reason) = non_send_reason(&ty) {
            self.report(
                "E0436",
                format!("value sent to thread_spawn is not `Send`: {reason}"),
                span,
                "pass owned scalar values, copy `Sync` data, or transfer encoded bytes",
            );
        }
    }

    pub(super) fn check_thread_access(
        &mut self,
        id: DefId,
        state: &State,
        write: bool,
        span: ByteSpan,
    ) {
        let conflict = state
            .thread_borrows
            .values()
            .any(|(target, exclusive)| *target == id && (*exclusive || write));
        if !conflict {
            return;
        }
        let name = self.def_name(id);
        let access = if write { "write" } else { "read" };
        self.report(
            "E0435",
            format!("parent {access} of `{name}` overlaps an active thread borrow"),
            span,
            "join the thread with thread_join before accessing this variable",
        );
    }

    pub(super) fn check_ptr_target_access(
        &mut self,
        pointer: DefId,
        state: &State,
        write: bool,
        span: ByteSpan,
    ) {
        if let Some((target, _)) = state.ptr_targets.get(&pointer).copied() {
            self.check_thread_access(target, state, write, span);
        }
    }

    pub(super) fn borrow_target(&self, operand: &Expr, state: &State) -> Option<DefId> {
        match &operand.kind {
            ExprKind::Unary {
                op: UnaryOp::Dereference,
                operand: inner,
            } => {
                let pointer = self.root_var_def(inner)?;
                Some(
                    state
                        .ptr_targets
                        .get(&pointer)
                        .map_or(pointer, |(target, _)| *target),
                )
            }
            _ => self.root_var_def(operand),
        }
    }
}
