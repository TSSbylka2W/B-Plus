use super::Rules;
use super::domain::{Bound, InFlightOp, Interval, ResourceKind, ResourceState, State, bound_cmp};
use super::lifecycle::has_locks;
use bpc_diagnostics::ByteSpan;
use bpc_resolver::DefId;
use std::cmp::Ordering;
use std::collections::BTreeSet;

impl Rules<'_> {
    pub fn check_leaks(&mut self, state: &State, span: ByteSpan) {
        let owned: Vec<(DefId, ResourceKind)> = state
            .resources
            .iter()
            .filter_map(|(id, resource)| match resource {
                ResourceState::Owned(kind) => Some((*id, *kind)),
                ResourceState::Invalid | ResourceState::Released | ResourceState::Moved => None,
            })
            .collect();
        for (id, kind) in owned {
            self.report_leak(id, kind, span);
        }
        let unchecked: Vec<(DefId, super::domain::CheckKind)> = state
            .unchecked
            .iter()
            .filter(|(id, _)| !self.unchecked_seen.contains(id))
            .map(|(id, kind)| (*id, *kind))
            .collect();
        for (id, kind) in unchecked {
            self.report_unchecked_unvalidated(id, kind);
        }
        if has_locks(state) {
            self.report_locks_held(span);
        }
        let pending: Vec<DefId> = state.pending_sends.keys().copied().collect();
        for id in pending {
            self.report_pending_send(id);
        }
        let mut operations: Vec<InFlightOp> = state.in_flight.values().cloned().collect();
        operations.sort_by_key(|operation| operation.sequence);
        for operation in &operations {
            self.report_in_flight_exit(operation);
        }
    }

    pub fn merge_states(&mut self, left: &State, right: &State, span: ByteSpan) -> State {
        let mut merged = State::default();
        super::state_join::merge_common_fields(left, right, &mut merged);
        self.merge_resources(left, right, &mut merged, span);
        super::state_join::merge_common_runtime(left, right, &mut merged);
        merged
    }

    fn merge_resources(&mut self, left: &State, right: &State, merged: &mut State, span: ByteSpan) {
        let invalid = |state: Option<&ResourceState>| matches!(state, Some(ResourceState::Invalid));
        let mut resource_keys: BTreeSet<DefId> = left.resources.keys().copied().collect();
        resource_keys.extend(right.resources.keys().copied());
        for id in resource_keys {
            let left_state = left.resources.get(&id);
            let right_state = right.resources.get(&id);
            if left_state == right_state {
                if let Some(state) = left_state {
                    merged.resources.insert(id, state.clone());
                }
                continue;
            }
            if invalid(left_state)
                && let Some(ResourceState::Owned(kind)) = right_state
            {
                merged.resources.insert(id, ResourceState::Owned(*kind));
                continue;
            }
            if invalid(right_state)
                && let Some(ResourceState::Owned(kind)) = left_state
            {
                merged.resources.insert(id, ResourceState::Owned(*kind));
                continue;
            }
            let leaked = match (left_state, right_state) {
                (_, Some(ResourceState::Owned(kind))) | (Some(ResourceState::Owned(kind)), _) => {
                    Some(*kind)
                }
                _ => None,
            };
            if let Some(kind) = leaked {
                self.report_leak(id, kind, span);
                merged.resources.insert(id, ResourceState::Released);
            } else if matches!(left_state, Some(ResourceState::Released))
                && matches!(
                    right_state,
                    Some(ResourceState::Released | ResourceState::Invalid)
                )
                || matches!(right_state, Some(ResourceState::Released))
                    && matches!(left_state, Some(ResourceState::Invalid))
            {
                merged.resources.insert(id, ResourceState::Released);
            } else if matches!(left_state, Some(ResourceState::Moved))
                && matches!(right_state, Some(ResourceState::Moved))
            {
                merged.resources.insert(id, ResourceState::Moved);
            } else if invalid(left_state) || invalid(right_state) {
                merged.resources.insert(id, ResourceState::Invalid);
            }
        }
    }

    pub fn join_states(&mut self, states: &[State], span: ByteSpan) -> Option<State> {
        let mut iter = states.iter();
        let first = iter.next()?.clone();
        let mut merged = first;
        for state in iter {
            merged = self.merge_states(&merged, state, span);
        }
        Some(merged)
    }

    pub fn widen_states(old: &State, new: &State) -> State {
        let mut widened = new.clone();
        for (key, depth) in &old.locks {
            let merged = widened.locks.get(key).copied().unwrap_or(0).max(*depth);
            widened.locks.insert(*key, merged);
        }
        for (id, interval) in &new.intervals {
            let Some(previous) = old.intervals.get(id) else {
                widened.intervals.insert(*id, interval.clone());
                continue;
            };
            let lo = if matches!(bound_cmp(&interval.lo, &previous.lo), Some(Ordering::Less)) {
                Bound::NegInf
            } else {
                interval.lo.clone()
            };
            let hi = if matches!(
                bound_cmp(&interval.hi, &previous.hi),
                Some(Ordering::Greater)
            ) {
                Bound::PosInf
            } else {
                interval.hi.clone()
            };
            widened.intervals.insert(*id, Interval { lo, hi });
        }
        for (id, interval) in &new.float_intervals {
            let widened_interval = match old.float_intervals.get(id) {
                Some(previous) if previous == interval => interval.clone(),
                Some(_) => super::float_domain::FloatInterval::unknown(),
                None => interval.clone(),
            };
            widened.float_intervals.insert(*id, widened_interval);
        }
        for id in &new.initialized {
            if !old.initialized.contains(id) {
                widened.initialized.remove(id);
            }
        }
        for id in &old.secret_vars {
            widened.secret_vars.insert(*id);
        }
        for id in &old.secret_allocs {
            widened.secret_allocs.insert(*id);
        }
        for id in &old.tainted_vars {
            widened.tainted_vars.insert(*id);
        }
        for id in &old.tainted_allocs {
            widened.tainted_allocs.insert(*id);
        }
        for id in &old.csprng_allocs {
            widened.csprng_allocs.insert(*id);
        }
        for id in &old.consumed_nonces {
            widened.consumed_nonces.insert(*id);
        }
        widened
            .alloc_roots
            .retain(|id, root| old.alloc_roots.get(id) == Some(root));
        widened
            .ptr_targets
            .retain(|id, target| old.ptr_targets.get(id) == Some(target));
        widened
            .thread_borrows
            .extend(old.thread_borrows.iter().map(|(key, value)| (*key, *value)));
        widened
            .task_tokens
            .extend(old.task_tokens.iter().map(|(key, value)| (*key, *value)));
        widened
    }
}
