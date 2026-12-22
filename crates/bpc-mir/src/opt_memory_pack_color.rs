use crate::ids::MirSlotId;
use crate::ir::{MirFunction, MirInstr, MirSlot};
use crate::opt_memory_pack_addr::AddrInfo;
use crate::opt_memory_pack_live::compute;
use crate::opt_memory_pack_slots::{analyze_effects, analyze_safety};
use std::cmp::Reverse;

const MAX_COLOR_SLOTS: usize = 64;

fn mark_pair(conflict: &mut [Vec<bool>], first: usize, second: usize) {
    if first == second {
        return;
    }
    if let Some(row) = conflict.get_mut(first)
        && let Some(entry) = row.get_mut(second)
    {
        *entry = true;
    }
    if let Some(row) = conflict.get_mut(second)
        && let Some(entry) = row.get_mut(first)
    {
        *entry = true;
    }
}

fn live_members(state: &[bool], index_of: &[Option<usize>]) -> Vec<usize> {
    let mut members = Vec::new();
    for (slot, &alive) in state.iter().enumerate() {
        if alive && let Some(Some(index)) = index_of.get(slot) {
            members.push(*index);
        }
    }
    members
}

fn mark_members(conflict: &mut [Vec<bool>], members: &[usize]) {
    for first in 0..members.len() {
        for second in first.saturating_add(1)..members.len() {
            mark_pair(conflict, members[first], members[second]);
        }
    }
}

fn mark_instruction(
    conflict: &mut [Vec<bool>],
    effect: &crate::opt_memory_pack_slots::Effect,
    after: &[bool],
    index_of: &[Option<usize>],
) {
    let mut reads = Vec::new();
    for read in &effect.reads {
        if let Some(Some(index)) = index_of.get(read.index()) {
            reads.push(*index);
        }
    }
    let mut writes = Vec::new();
    for write in &effect.writes {
        if let Some(Some(index)) = index_of.get(write.slot.index()) {
            writes.push(*index);
        }
    }
    let live = live_members(after, index_of);
    for &write in &writes {
        for &read in &reads {
            mark_pair(conflict, write, read);
        }
        for &other in &live {
            mark_pair(conflict, write, other);
        }
    }
    for first in 0..writes.len() {
        for second in first.saturating_add(1)..writes.len() {
            mark_pair(conflict, writes[first], writes[second]);
        }
    }
}

fn build_conflicts(
    function: &MirFunction,
    info: &AddrInfo,
    safe: &[bool],
    eligible: &[usize],
) -> Vec<Vec<bool>> {
    let count = eligible.len();
    let mut conflict = vec![vec![false; count]; count];
    let mut index_of = vec![None; function.slots.len()];
    for (index, &slot) in eligible.iter().enumerate() {
        index_of[slot] = Some(index);
    }
    let effects = analyze_effects(function, info);
    let liveness = compute(function, &effects, safe);
    for (block_index, block) in function.blocks.iter().enumerate() {
        if let Some(state) = liveness.live_in.get(block_index) {
            mark_members(&mut conflict, &live_members(state, &index_of));
        }
        for position in 0..block.instrs.len() {
            let after = liveness
                .after
                .get(block_index)
                .and_then(|row| row.get(position));
            if let Some(after) = after {
                mark_members(&mut conflict, &live_members(after, &index_of));
                if let Some(effect) = effects.get(block_index).and_then(|row| row.get(position)) {
                    mark_instruction(&mut conflict, effect, after, &index_of);
                }
            }
        }
    }
    conflict
}

pub fn color_slots(function: &mut MirFunction, info: &AddrInfo) -> bool {
    let safe = analyze_safety(function, info);
    let mut eligible: Vec<usize> = safe
        .iter()
        .enumerate()
        .filter_map(|(slot, &is_safe)| is_safe.then_some(slot))
        .collect();
    if eligible.len() < 2 || eligible.len() > MAX_COLOR_SLOTS {
        return false;
    }
    let old_slots = function.slots.clone();
    eligible.sort_by(|&first, &second| {
        Reverse(old_slots[first].bytes)
            .cmp(&Reverse(old_slots[second].bytes))
            .then(first.cmp(&second))
    });
    let conflict = build_conflicts(function, info, &safe, &eligible);
    let count = eligible.len();
    let mut assigned: Vec<Option<usize>> = vec![None; count];
    let mut color_slots: Vec<MirSlot> = Vec::new();
    for index in 0..count {
        let mut color = 0;
        loop {
            let fits =
                (0..count).all(|other| assigned[other] != Some(color) || !conflict[index][other]);
            if fits {
                break;
            }
            color = color.saturating_add(1);
        }
        if color >= color_slots.len() {
            color_slots.push(MirSlot {
                bytes: 0,
                align: 1,
                unique: false,
                disjoint: false,
            });
        }
        assigned[index] = Some(color);
        let old = eligible[index];
        if let Some(merged) = color_slots.get_mut(color) {
            merged.bytes = merged.bytes.max(old_slots[old].bytes);
            merged.align = merged.align.max(old_slots[old].align);
        }
    }
    let mut old_to_new = vec![0_usize; old_slots.len()];
    for (index, &old) in eligible.iter().enumerate() {
        if let Some(Some(color)) = assigned.get(index) {
            old_to_new[old] = *color;
        }
    }
    let mut new_slots = color_slots;
    for (old, slot) in old_slots.iter().enumerate() {
        if !safe.get(old).copied().unwrap_or(false) {
            old_to_new[old] = new_slots.len();
            new_slots.push(slot.clone());
        }
    }
    let mut changed = new_slots != old_slots;
    for block in &mut function.blocks {
        for instr in &mut block.instrs {
            if let MirInstr::SlotAddr { slot, .. } = instr
                && let Some(&mapped) = old_to_new.get(slot.index())
                && mapped != slot.index()
            {
                *slot = MirSlotId::new(mapped);
                changed = true;
            }
        }
    }
    function.slots = new_slots;
    changed
}
