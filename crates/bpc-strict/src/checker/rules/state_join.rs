use super::Rules;
use super::domain::{ResourceState, State};
use bpc_diagnostics::ByteSpan;
use bpc_resolver::DefId;
use std::collections::BTreeSet;

pub(super) fn merge_common_fields(left: &State, right: &State, merged: &mut State) {
    for (id, interval) in &left.intervals {
        if let Some(other) = right.intervals.get(id) {
            merged.intervals.insert(*id, interval.join(other));
        }
    }
    for (id, interval) in &left.float_intervals {
        if let Some(other) = right.float_intervals.get(id) {
            merged.float_intervals.insert(*id, interval.join(other));
        }
    }
    for relation in &left.relations {
        if right.relations.contains(relation) {
            merged.relations.push(relation.clone());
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
    for (id, length) in &left.slice_min_lens {
        if right.slice_min_lens.get(id) == Some(length) {
            merged.slice_min_lens.insert(*id, *length);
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
    for (id, size) in &left.alloc_sizes {
        if right.alloc_sizes.get(id) == Some(size) {
            merged.alloc_sizes.insert(*id, size.clone());
        }
    }
    for (id, root) in &left.alloc_roots {
        if right.alloc_roots.get(id) == Some(root) {
            merged.alloc_roots.insert(*id, *root);
        }
    }
    merge_security_sets(left, right, merged);
    for (id, target) in &left.ptr_targets {
        if right.ptr_targets.get(id) == Some(target) {
            merged.ptr_targets.insert(*id, *target);
        }
    }
    for (token, borrow) in left
        .thread_borrows
        .iter()
        .chain(right.thread_borrows.iter())
    {
        merged.thread_borrows.insert(*token, *borrow);
    }
    for (id, token) in left.task_tokens.iter().chain(right.task_tokens.iter()) {
        merged.task_tokens.insert(*id, *token);
    }
}

fn merge_security_sets(left: &State, right: &State, merged: &mut State) {
    merged
        .secret_vars
        .extend(left.secret_vars.iter().chain(&right.secret_vars));
    merged
        .secret_allocs
        .extend(left.secret_allocs.iter().chain(&right.secret_allocs));
    merged
        .tainted_vars
        .extend(left.tainted_vars.iter().chain(&right.tainted_vars));
    merged
        .tainted_allocs
        .extend(left.tainted_allocs.iter().chain(&right.tainted_allocs));
    merged
        .csprng_allocs
        .extend(left.csprng_allocs.iter().chain(&right.csprng_allocs));
    merged
        .consumed_nonces
        .extend(left.consumed_nonces.iter().chain(&right.consumed_nonces));
}

pub(super) fn merge_common_runtime(left: &State, right: &State, merged: &mut State) {
    for (key, depth) in &left.locks {
        merged.locks.insert(*key, *depth);
    }
    for (key, depth) in &right.locks {
        let merged_depth = merged.locks.get(key).copied().unwrap_or(0).max(*depth);
        merged.locks.insert(*key, merged_depth);
    }
    merged.locks.retain(|_, depth| *depth > 0);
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
    for (id, target) in &left.pending_waits {
        if right.pending_waits.get(id) == Some(target) {
            merged.pending_waits.insert(*id, target.clone());
        }
    }
    for (buffer, operation) in &left.in_flight {
        merged.in_flight.insert(*buffer, operation.clone());
    }
    for (buffer, operation) in &right.in_flight {
        merged
            .in_flight
            .entry(*buffer)
            .or_insert_with(|| operation.clone());
    }
}

fn merge_silent_resources(left: &State, right: &State, merged: &mut State) {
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
}

impl Rules<'_> {
    pub fn join_silent(left: &State, right: &State) -> State {
        let mut merged = State::default();
        merge_common_fields(left, right, &mut merged);
        merge_silent_resources(left, right, &mut merged);
        merge_common_runtime(left, right, &mut merged);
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
