use super::Rules;
use super::domain::{State, ThreadAccess, ThreadBorrow};
use super::expr::Value;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Expr, ExprKind, UnaryOp};
use bpc_resolver::{DefId, DefKind};
use bpc_typecheck::Ty;

const POINTER_READ: ThreadAccess = ThreadAccess::read();
const POINTER_WRITE: ThreadAccess = ThreadAccess::write();
const POINTER_ATOMIC_READ: ThreadAccess = ThreadAccess::atomic_read();
const POINTER_ATOMIC_WRITE: ThreadAccess = ThreadAccess::atomic_write();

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

fn pointer_accesses(name: &str) -> &'static [(usize, ThreadAccess)] {
    match name {
        "mem_write_u8" | "mem_write_i64" | "mem_set" | "mem_free" | "mem_free_secret"
        | "mem_mark_secret" => &[(0, POINTER_WRITE)],
        "mem_read_u8" | "mem_read_i64" | "strlen" => &[(0, POINTER_READ)],
        "mem_copy" => &[(0, POINTER_WRITE), (1, POINTER_READ)],
        "mem_const_eq" | "strcmp" => &[(0, POINTER_READ), (1, POINTER_READ)],
        "file_read" | "net_recv" | "net_udp_recv_from" | "net_iocp_recv" | "af_xdp_recv"
        | "rio_recv" => &[(1, POINTER_WRITE)],
        "file_write" | "net_send" | "net_udp_send_to" | "net_iocp_send" | "af_xdp_send"
        | "rio_send" => &[(1, POINTER_READ)],
        "io_uring_recv" => &[(2, POINTER_WRITE)],
        "io_uring_send" => &[(2, POINTER_READ)],
        "atomic_load" | "futex_wait" | "futex_wake" => &[(0, POINTER_ATOMIC_READ)],
        "atomic_store" | "atomic_add" | "atomic_cas" | "mutex_lock" | "mutex_unlock" => {
            &[(0, POINTER_ATOMIC_WRITE)]
        }
        _ => &[],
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
        let callee_access = args.first().map_or(ThreadAccess::exclusive(), |callee| {
            super::thread_scan::thread_param_access(callee, self.program)
        });
        let (target, allocation, mut access) =
            if let Some((target, ref_mutable)) = values.get(1).and_then(|value| value.ref_target) {
                let mut access = callee_access;
                if ref_mutable || matches!(self.expr_ty(arg), Ty::MutRef(_)) {
                    access.add_plain_write();
                }
                (target, false, access)
            } else if let Some(root) = values.get(1).and_then(|value| value.alloc_root) {
                (root, true, callee_access)
            } else {
                return;
            };
        if access.is_empty() {
            access = ThreadAccess::read();
        }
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
            .any(|other| other.target == target && access.races(other.access));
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
        state.thread_borrows.insert(
            span.start(),
            ThreadBorrow {
                target,
                access,
                allocation,
            },
        );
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

    fn report_race(&mut self, target: DefId, span: ByteSpan) {
        let name = self.def_name(target);
        self.report(
            "E0435",
            format!("parent access to `{name}` overlaps an active thread borrow"),
            span,
            "join the thread with thread_join before accessing this variable",
        );
    }

    pub(super) fn check_thread_access(
        &mut self,
        id: DefId,
        state: &State,
        write: bool,
        span: ByteSpan,
    ) {
        let parent = if write {
            ThreadAccess::write()
        } else {
            ThreadAccess::read()
        };
        let conflict = state
            .thread_borrows
            .values()
            .any(|borrow| !borrow.allocation && borrow.target == id && borrow.access.races(parent));
        if conflict {
            self.report_race(id, span);
        }
    }

    pub(super) fn check_alloc_race(
        &mut self,
        root: DefId,
        access: ThreadAccess,
        state: &State,
        span: ByteSpan,
    ) {
        let conflict = state.thread_borrows.values().any(|borrow| {
            borrow.allocation && borrow.target == root && borrow.access.races(access)
        });
        if conflict {
            self.report_race(root, span);
        }
    }

    pub(super) fn check_alloc_var_access(
        &mut self,
        id: DefId,
        access: ThreadAccess,
        state: &State,
        span: ByteSpan,
    ) {
        let root = state.alloc_roots.get(&id).copied().unwrap_or(id);
        self.check_alloc_race(root, access, state, span);
    }

    pub(super) fn check_pointer_races(
        &mut self,
        name: &str,
        values: &[Value],
        state: &State,
        span: ByteSpan,
    ) {
        for (index, access) in pointer_accesses(name) {
            let Some(root) = values.get(*index).and_then(|value| value.alloc_root) else {
                continue;
            };
            self.check_alloc_race(root, *access, state, span);
        }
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
