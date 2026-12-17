use super::Rules;
use super::domain::{ResourceState, State};
use bpc_diagnostics::ByteSpan;
use bpc_resolver::DefId;
use std::collections::BTreeSet;

fn merge_async_waits(left: &State, right: &State, merged: &mut State) {
    merged.in_flight = left.in_flight.clone().or_else(|| right.in_flight.clone());
    for id in &left.pending_waits {
        if right.pending_waits.contains(id) {
            merged.pending_waits.insert(*id);
        }
    }
}

impl Rules<'_> {
    pub fn join_silent(left: &State, right: &State) -> State {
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
        let mut keys: BTreeSet<DefId> = left.resources.keys().copied().collect();
        keys.extend(right.resources.keys().copied());
        for id in keys {
            let a = left.resources.get(&id);
            let b = right.resources.get(&id);
            let chosen = if a == b {
                a.cloned()
            } else if let Some(ResourceState::Owned(kind)) = a {
                Some(ResourceState::Owned(*kind))
            } else if let Some(ResourceState::Owned(kind)) = b {
                Some(ResourceState::Owned(*kind))
            } else {
                match (a, b) {
                    (
                        Some(ResourceState::Released),
                        Some(ResourceState::Released | ResourceState::Invalid),
                    )
                    | (Some(ResourceState::Invalid), Some(ResourceState::Released)) => {
                        Some(ResourceState::Released)
                    }
                    (Some(ResourceState::Moved), Some(ResourceState::Moved)) => {
                        Some(ResourceState::Moved)
                    }
                    (Some(ResourceState::Invalid), Some(ResourceState::Invalid)) => {
                        Some(ResourceState::Invalid)
                    }
                    _ => None,
                }
            };
            if let Some(chosen) = chosen {
                merged.resources.insert(id, chosen);
            }
        }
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
        merge_async_waits(left, right, &mut merged);
        merged
    }

    pub fn merge_loop_states(&mut self, entry: &State, back: &State, span: ByteSpan) -> State {
        for (id, resource) in &back.resources {
            if !entry.resources.contains_key(id)
                && let ResourceState::Owned(kind) = resource
            {
                self.report_leak(*id, *kind, span);
            }
        }
        let mut merged = Self::join_silent(entry, back);
        merged.resources.clear();
        for (id, resource) in &entry.resources {
            merged.resources.insert(*id, resource.clone());
        }
        merged
    }
}
