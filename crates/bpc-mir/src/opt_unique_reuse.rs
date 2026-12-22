use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use crate::opt_contraction_addr::{Addr, analyze, unsafe_slots};
use crate::opt_stream_fusion_ops::collect_uses;
use std::collections::{HashMap, HashSet};

const MAX_ROUNDS: usize = 16;

pub fn reuse_unique_slots(function: &mut MirFunction) -> bool {
    let mut changed = false;
    for _ in 0..MAX_ROUNDS {
        if !reuse_once(function) {
            break;
        }
        changed = true;
    }
    changed
}

fn reuse_once(function: &mut MirFunction) -> bool {
    if function.blocks.len() != 1 {
        return false;
    }
    let addrs = analyze(function);
    let unsafe_slots = unsafe_slots(function, &addrs);
    let lives = slot_lifetimes(function, &addrs);
    let Some((source, target)) = choose_pair(function, &lives, &unsafe_slots) else {
        return false;
    };
    rewrite_slot(function, target, source);
    compact_slots(function, target);
    true
}

fn slot_lifetimes(
    function: &MirFunction,
    addrs: &HashMap<MirVReg, Addr>,
) -> Vec<Option<(usize, usize)>> {
    let mut lives: Vec<Option<(usize, usize)>> = vec![None; function.slots.len()];
    let Some(block) = function.blocks.first() else {
        return lives;
    };
    let skip = initial_zero_prefix(function, &block.instrs);
    for (position, instr) in block.instrs.iter().enumerate() {
        if position < skip {
            continue;
        }
        let mut roots = HashSet::new();
        collect_roots(instr, addrs, &mut roots);
        for root in roots {
            if let Some(entry) = lives.get_mut(root.index()) {
                *entry = Some(match *entry {
                    Some((first, last)) => (first, position.max(last)),
                    None => (position, position),
                });
            }
        }
    }
    lives
}

fn initial_zero_prefix(function: &MirFunction, instrs: &[MirInstr]) -> usize {
    let total = function.slots.len().saturating_mul(2);
    if total == 0 || total > instrs.len() {
        return 0;
    }
    for index in 0..function.slots.len() {
        let address = &instrs[index * 2];
        let zero = &instrs[index * 2 + 1];
        let matches = matches!(
            (address, zero),
            (
                MirInstr::SlotAddr { dest, slot },
                MirInstr::Zero { address, .. }
            ) if slot.index() == index && dest == address
        );
        if !matches {
            return 0;
        }
    }
    total
}

fn collect_roots(instr: &MirInstr, addrs: &HashMap<MirVReg, Addr>, roots: &mut HashSet<MirSlotId>) {
    if let MirInstr::SlotAddr { slot, .. } = instr {
        roots.insert(*slot);
    }
    let mut used = HashSet::new();
    collect_uses(instr, &mut used);
    for reg in used {
        if let Some(addr) = addrs.get(&reg) {
            roots.insert(addr.root);
        }
    }
}

fn choose_pair(
    function: &MirFunction,
    lives: &[Option<(usize, usize)>],
    unsafe_slots: &HashSet<MirSlotId>,
) -> Option<(MirSlotId, MirSlotId)> {
    let mut candidates = Vec::new();
    for (source_index, source) in function.slots.iter().enumerate() {
        let source_id = MirSlotId::new(source_index);
        if !source.unique || unsafe_slots.contains(&source_id) {
            continue;
        }
        let Some((_, source_last)) = lives.get(source_index).copied().flatten() else {
            continue;
        };
        for (target_index, target) in function.slots.iter().enumerate() {
            let target_id = MirSlotId::new(target_index);
            if target_index == source_index
                || target.bytes != source.bytes
                || target.align > source.align
                || unsafe_slots.contains(&target_id)
            {
                continue;
            }
            let Some((target_first, _)) = lives.get(target_index).copied().flatten() else {
                continue;
            };
            if target_first > source_last {
                candidates.push((target_first, source_id, target_id));
            }
        }
    }
    candidates
        .into_iter()
        .min_by_key(|(first, _, _)| *first)
        .map(|(_, source, target)| (source, target))
}

fn rewrite_slot(function: &mut MirFunction, target: MirSlotId, source: MirSlotId) {
    for block in &mut function.blocks {
        for instr in &mut block.instrs {
            if let MirInstr::SlotAddr { slot, .. } = instr
                && *slot == target
            {
                *slot = source;
            }
        }
    }
}

fn compact_slots(function: &mut MirFunction, removed: MirSlotId) {
    let index = removed.index();
    if index >= function.slots.len() {
        return;
    }
    function.slots.remove(index);
    for block in &mut function.blocks {
        for instr in &mut block.instrs {
            if let MirInstr::SlotAddr { slot, .. } = instr
                && slot.index() > index
            {
                *slot = MirSlotId::new(slot.index() - 1);
            }
        }
    }
}
