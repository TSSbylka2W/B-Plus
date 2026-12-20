use super::Rules;
use super::domain::{CheckKind, InFlightOp, ResourceState, State};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::Expr;
use bpc_resolver::DefId;
use std::collections::{BTreeMap, BTreeSet};

pub type LockKey = Option<DefId>;

#[derive(Clone)]
pub struct ScopeFrame {
    pub locals: BTreeSet<DefId>,
    pub locks_entry: BTreeMap<LockKey, u32>,
}

pub fn has_locks(state: &State) -> bool {
    state.locks.values().any(|depth| *depth > 0)
}

impl Rules<'_> {
    pub(super) fn reset_scopes(&mut self) {
        self.scopes.clear();
    }

    pub(super) fn register_local(&mut self, id: DefId) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.locals.insert(id);
        }
    }

    pub(super) fn push_scope(&mut self, state: &State) {
        self.scopes.push(ScopeFrame {
            locals: BTreeSet::new(),
            locks_entry: state.locks.clone(),
        });
    }

    pub(super) fn close_scope(&mut self, state: Option<&mut State>, span: ByteSpan) {
        let Some(frame) = self.scopes.pop() else {
            return;
        };
        let Some(state) = state else {
            return;
        };
        self.report_scope_exit(&frame, state, span);
        Self::clean_scope(&frame, state);
    }

    pub(super) fn unwind_scopes(&mut self, from: usize, state: &State, span: ByteSpan) -> State {
        let frames: Vec<ScopeFrame> = self.scopes.iter().skip(from).cloned().collect();
        let mut cleaned = state.clone();
        for frame in frames.iter().rev() {
            self.report_scope_exit(frame, &cleaned, span);
            Self::clean_scope(frame, &mut cleaned);
        }
        cleaned
    }

    pub(super) fn push_loop_frame(&mut self) {
        let scope_base = self.scopes.len();
        self.loops.push(super::LoopFrame {
            breaks: Vec::new(),
            continues: Vec::new(),
            scope_base,
        });
    }

    pub(super) fn pop_loop_frame(&mut self) -> super::LoopFrame {
        self.loops.pop().unwrap_or(super::LoopFrame {
            breaks: Vec::new(),
            continues: Vec::new(),
            scope_base: self.scopes.len(),
        })
    }

    pub(super) fn record_loop_exit(&mut self, state: &State, span: ByteSpan, is_break: bool) {
        let Some(scope_base) = self.loops.last().map(|frame| frame.scope_base) else {
            return;
        };
        let cleaned = self.unwind_scopes(scope_base, state, span);
        if let Some(frame) = self.loops.last_mut() {
            if is_break {
                frame.breaks.push(cleaned);
            } else {
                frame.continues.push(cleaned);
            }
        }
    }

    pub(super) fn apply_mutex_builtin(
        &mut self,
        name: &str,
        args: &[Expr],
        state: &mut State,
        span: ByteSpan,
    ) {
        if name == "mutex_rank" {
            self.apply_mutex_rank(args, span);
            return;
        }
        if !matches!(name, "mutex_lock" | "mutex_unlock") {
            return;
        }
        let key = args.first().and_then(|arg| self.root_var_def(arg));
        let depth = state.locks.get(&key).copied().unwrap_or(0);
        if name == "mutex_lock" {
            if depth >= 1 {
                self.report(
                    "E0451",
                    "mutex is already locked in this scope".to_owned(),
                    span,
                    "release the mutex with `mutex_unlock` before locking it again",
                );
            }
            self.check_lock_order(key, state, span);
            state.locks.insert(key, depth.saturating_add(1));
        } else if depth <= 1 {
            state.locks.remove(&key);
        } else {
            state.locks.insert(key, depth - 1);
        }
    }

    fn report_scope_exit(&mut self, frame: &ScopeFrame, state: &State, span: ByteSpan) {
        for id in &frame.locals {
            if let Some(ResourceState::Owned(kind)) = state.resources.get(id) {
                self.report_leak(*id, *kind, span);
            }
            if let Some(kind) = state.unchecked.get(id)
                && !self.unchecked_seen.contains(id)
            {
                self.report_unchecked_unvalidated(*id, *kind);
            }
        }
        let pending: Vec<DefId> = state
            .pending_sends
            .iter()
            .filter(|(id, obligation)| {
                frame.locals.contains(id)
                    || obligation
                        .buffer
                        .is_some_and(|buffer| frame.locals.contains(&buffer))
                    || obligation
                        .socket
                        .is_some_and(|socket| frame.locals.contains(&socket))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in pending {
            self.report_pending_send(id);
        }
        let leaving: Vec<InFlightOp> = state
            .in_flight
            .values()
            .filter(|operation| {
                frame.locals.contains(&operation.buffer)
                    || operation
                        .socket
                        .is_some_and(|socket| frame.locals.contains(&socket))
                    || operation.fd.is_some_and(|fd| frame.locals.contains(&fd))
            })
            .cloned()
            .collect();
        for operation in &leaving {
            self.report_in_flight_exit(operation);
        }
        for (key, depth) in &state.locks {
            let entry = frame.locks_entry.get(key).copied().unwrap_or(0);
            if *depth > entry {
                self.report_locks_held(span);
                break;
            }
        }
    }

    fn clean_scope(frame: &ScopeFrame, state: &mut State) {
        let locals = &frame.locals;
        let mut tokens = Vec::new();
        for id in locals {
            state.resources.remove(id);
            state.unchecked.remove(id);
            state.pending_sends.remove(id);
            state.pending_waits.remove(id);
            state.timeouts.remove(id);
            state.alloc_sizes.remove(id);
            state.alloc_roots.remove(id);
            state.ptr_targets.remove(id);
            if let Some(token) = state.task_tokens.remove(id) {
                tokens.push(token);
            }
            state.secret_vars.remove(id);
            state.secret_allocs.remove(id);
            state.tainted_vars.remove(id);
            state.tainted_allocs.remove(id);
            state.csprng_allocs.remove(id);
            state.consumed_nonces.remove(id);
        }
        for token in tokens {
            state.thread_borrows.remove(&token);
        }
        state.pending_sends.retain(|_, obligation| {
            !obligation
                .buffer
                .is_some_and(|buffer| locals.contains(&buffer))
                && !obligation
                    .socket
                    .is_some_and(|socket| locals.contains(&socket))
        });
        state.in_flight.retain(|_, operation| {
            !locals.contains(&operation.buffer)
                && !operation
                    .socket
                    .is_some_and(|socket| locals.contains(&socket))
                && !operation.fd.is_some_and(|fd| locals.contains(&fd))
        });
        state
            .pending_waits
            .retain(|_, target| !target.handle.is_some_and(|handle| locals.contains(&handle)));
        state
            .thread_borrows
            .retain(|_, borrow| !locals.contains(&borrow.target));
        let keys: Vec<LockKey> = state.locks.keys().copied().collect();
        for key in keys {
            let current = state.locks.get(&key).copied().unwrap_or(0);
            let entry = frame.locks_entry.get(&key).copied().unwrap_or(0);
            if current > entry {
                if entry == 0 {
                    state.locks.remove(&key);
                } else {
                    state.locks.insert(key, entry);
                }
            } else if current == 0 {
                state.locks.remove(&key);
            }
        }
    }

    pub(super) fn report_unchecked_unvalidated(&mut self, id: DefId, kind: CheckKind) {
        let detail = match kind {
            CheckKind::Status => "negative error status",
            CheckKind::AllocZero => "null allocation result",
        };
        let name = self.def_name(id);
        self.report(
            "E0416",
            format!("unchecked {detail} in `{name}` is never validated"),
            self.def_span(id),
            "compare the result with a constant before the variable leaves scope",
        );
    }

    pub(super) fn report_pending_send(&mut self, id: DefId) {
        let name = self.def_name(id);
        self.report(
            "E0419",
            format!("network send obligation in `{name}` is abandoned before completion"),
            self.def_span(id),
            "compare the result with the full byte count or complete the send on every path",
        );
    }

    pub(super) fn report_in_flight_exit(&mut self, operation: &InFlightOp) {
        let buffer = self.def_name(operation.buffer);
        let operation_name = operation.operation.clone();
        self.report(
            "E0423",
            format!(
                "buffer `{buffer}` is still in flight in `{operation_name}` when the scope exits"
            ),
            self.def_span(operation.buffer),
            "prove completion with the matching kernel wait before the buffer leaves scope",
        );
    }

    pub(super) fn report_locks_held(&mut self, span: ByteSpan) {
        self.report(
            "E0413",
            "lock is still held when the scope exits".to_owned(),
            span,
            "call `mutex_unlock` on every path before leaving the scope",
        );
    }
}
