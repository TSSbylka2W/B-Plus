use super::Rules;
use super::domain::{
    Bound, CheckKind, Interval, ResourceKind, ResourceState, SendObligation, State, bound_cmp,
};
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
        let unchecked: Vec<(DefId, CheckKind)> = state
            .unchecked
            .iter()
            .filter(|(id, _)| !self.unchecked_seen.contains(id))
            .map(|(id, kind)| (*id, *kind))
            .collect();
        for (id, kind) in unchecked {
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
        if state.lock_depth > 0 {
            self.report(
                "E0413",
                "lock is still held when the scope exits".to_owned(),
                span,
                "call `mutex_unlock` on every path before leaving the scope",
            );
        }
        let pending: Vec<(DefId, SendObligation)> = state
            .pending_sends
            .iter()
            .map(|(id, obligation)| (*id, obligation.clone()))
            .collect();
        for (id, _obligation) in pending {
            let name = self.def_name(id);
            self.report(
                "E0419",
                format!("network send obligation in `{name}` is abandoned before completion"),
                self.def_span(id),
                "compare the result with the full byte count or complete the send on every path",
            );
        }
        if let Some(operation) = &state.in_flight {
            let buffer = self.def_name(operation.buffer);
            let operation_name = operation.operation.clone();
            self.report(
                "E0423",
                format!("buffer `{buffer}` is still in flight in `{operation_name}` when the scope exits"),
                self.def_span(operation.buffer),
                "prove completion with the matching kernel wait before the buffer leaves scope",
            );
        }
    }

    pub fn merge_states(&mut self, left: &State, right: &State, span: ByteSpan) -> State {
        let mut merged = State::default();
        for (id, interval) in &left.intervals {
            if let Some(other) = right.intervals.get(id) {
                merged.intervals.insert(*id, interval.join(other));
            }
        }
        for id in &left.initialized {
            if right.initialized.contains(id) {
                merged.initialized.insert(*id);
            }
        }
        for (id, init) in &left.arrays {
            if let Some(other) = right.arrays.get(id) {
                merged.arrays.insert(*id, init.intersect(other));
            }
        }
        for (id, init) in &left.structs {
            if let Some(other) = right.structs.get(id) {
                merged.structs.insert(*id, init.intersect(other));
            }
        }
        self.merge_resources(left, right, &mut merged, span);
        for (id, kind) in &left.unchecked {
            merged.unchecked.insert(*id, *kind);
        }
        for (id, kind) in &right.unchecked {
            merged.unchecked.insert(*id, *kind);
        }
        for (id, values) in &left.excluded {
            if let Some(other) = right.excluded.get(id) {
                let common: BTreeSet<i128> = values.intersection(other).copied().collect();
                if !common.is_empty() {
                    merged.excluded.insert(*id, common);
                }
            }
        }
        for (id, length) in &left.slice_lens {
            if right.slice_lens.get(id) == Some(length) {
                merged.slice_lens.insert(*id, *length);
            }
        }
        for (id, origin) in &left.slice_origin {
            if right.slice_origin.get(id) == Some(origin) {
                merged.slice_origin.insert(*id, *origin);
            }
        }
        for (id, root) in &left.ref_roots {
            if right.ref_roots.get(id) == Some(root) {
                merged.ref_roots.insert(*id, *root);
            }
        }
        merged.lock_depth = left.lock_depth.max(right.lock_depth);
        for id in &left.timeouts {
            if right.timeouts.contains(id) {
                merged.timeouts.insert(*id);
            }
        }
        for (id, obligation) in &left.pending_sends {
            merged.pending_sends.insert(*id, obligation.clone());
        }
        for (id, obligation) in &right.pending_sends {
            merged.pending_sends.insert(*id, obligation.clone());
        }
        merged.in_flight = left.in_flight.clone().or_else(|| right.in_flight.clone());
        for id in &left.pending_waits {
            if right.pending_waits.contains(id) {
                merged.pending_waits.insert(*id);
            }
        }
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
        widened.lock_depth = old.lock_depth.max(new.lock_depth);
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
        for id in &new.initialized {
            if !old.initialized.contains(id) {
                widened.initialized.remove(id);
            }
        }
        widened
    }
}
