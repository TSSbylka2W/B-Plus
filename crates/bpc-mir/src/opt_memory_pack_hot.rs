use crate::ids::MirSlotId;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_memory_pack_addr::{AddrInfo, terminator_uses};
use crate::opt_string_cfg::instr_uses;

fn add(heat: &mut [u64], slot: MirSlotId, amount: u64) {
    if let Some(entry) = heat.get_mut(slot.index()) {
        *entry = entry.saturating_add(amount);
    }
}

fn count_heat(function: &MirFunction, info: &AddrInfo) -> Vec<u64> {
    let mut heat = vec![0_u64; function.slots.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::SlotAddr { slot, .. } = instr {
                add(&mut heat, *slot, 1);
            }
            for reg in instr_uses(instr) {
                if let Some(slot) = info.slot(reg) {
                    add(&mut heat, slot, 1);
                }
            }
        }
        for reg in terminator_uses(block.terminator.as_ref()) {
            if let Some(slot) = info.slot(reg) {
                add(&mut heat, slot, 1);
            }
        }
    }
    heat
}

pub fn reorder_hot(function: &mut MirFunction, info: &AddrInfo) -> bool {
    let count = function.slots.len();
    if count < 2 {
        return false;
    }
    let heat = count_heat(function, info);
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&first, &second| heat[second].cmp(&heat[first]).then(first.cmp(&second)));
    if order
        .iter()
        .enumerate()
        .all(|(position, &old)| position == old)
    {
        return false;
    }
    let mut old_to_new = vec![0_usize; count];
    let mut new_slots = Vec::with_capacity(count);
    for (position, &old) in order.iter().enumerate() {
        old_to_new[old] = position;
        if let Some(slot) = function.slots.get(old) {
            new_slots.push(slot.clone());
        }
    }
    for block in &mut function.blocks {
        for instr in &mut block.instrs {
            if let MirInstr::SlotAddr { slot, .. } = instr
                && let Some(&mapped) = old_to_new.get(slot.index())
            {
                *slot = MirSlotId::new(mapped);
            }
        }
    }
    function.slots = new_slots;
    true
}
