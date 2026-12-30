use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_sparse_ops::{
    may_write_memory, predecessors, replace_instr_uses, replace_term_uses,
};
use crate::opt_string_cfg::{instr_uses, term_uses};
use std::collections::HashMap;

const MAX_INSTRS: usize = 40_000;
const MAX_VREGS: usize = 8_000;
const MAX_REWRITES: usize = 16;

#[derive(Clone)]
struct IndexKey {
    slot: usize,
    index: MirVReg,
    scale: u32,
}

pub struct Plan {
    body: usize,
    body_instr: usize,
    guard_dest: MirVReg,
    body_dest: MirVReg,
}

pub fn reuse_sparse_guards(function: &mut MirFunction) {
    let instr_count: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if instr_count > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        return;
    }
    for _ in 0..MAX_REWRITES {
        let Some(plan) = find_plan(function) else {
            break;
        };
        if !apply_plan(function, &plan) {
            break;
        }
    }
}

fn base_slots(function: &MirFunction) -> HashMap<MirVReg, usize> {
    let mut slots = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::SlotAddr { dest, slot } = instr {
                slots.insert(*dest, slot.index());
            }
        }
    }
    slots
}

fn block_addresses(
    block: &crate::ir::MirBlock,
    base_slots: &HashMap<MirVReg, usize>,
) -> HashMap<MirVReg, IndexKey> {
    let mut keys = HashMap::new();
    for instr in &block.instrs {
        if let MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } = instr
            && let Some(slot) = base_slots.get(base)
        {
            keys.insert(
                *dest,
                IndexKey {
                    slot: *slot,
                    index: *index,
                    scale: *scale,
                },
            );
        }
    }
    keys
}

fn definition_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr)
                && let Some(slot) = counts.get_mut(dest.index())
            {
                *slot = slot.saturating_add(1);
            }
        }
    }
    counts
}

fn use_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            for reg in instr_uses(instr) {
                if let Some(slot) = counts.get_mut(reg.index()) {
                    *slot = slot.saturating_add(1);
                }
            }
        }
        for reg in term_uses(block.terminator.as_ref()) {
            if let Some(slot) = counts.get_mut(reg.index()) {
                *slot = slot.saturating_add(1);
            }
        }
    }
    counts
}

fn find_plan(function: &MirFunction) -> Option<Plan> {
    let defs = definition_counts(function);
    let uses = use_counts(function);
    let base_slots = base_slots(function);
    let preds = predecessors(function);
    for (guard_index, guard) in function.blocks.iter().enumerate() {
        let Some(MirTerminator::Branch {
            then_block,
            else_block,
            ..
        }) = guard.terminator.as_ref()
        else {
            continue;
        };
        let guard_keys = block_addresses(guard, &base_slots);
        for successor in [then_block.index(), else_block.index()] {
            if successor == guard_index
                || preds.get(successor).map(Vec::as_slice) != Some(&[guard_index][..])
            {
                continue;
            }
            let Some(plan) = match_successor(
                function,
                guard_index,
                successor,
                &guard_keys,
                &base_slots,
                &defs,
                &uses,
            ) else {
                continue;
            };
            return Some(plan);
        }
    }
    None
}

fn match_successor(
    function: &MirFunction,
    guard_index: usize,
    body_index: usize,
    guard_keys: &HashMap<MirVReg, IndexKey>,
    base_slots: &HashMap<MirVReg, usize>,
    defs: &[u32],
    uses: &[u32],
) -> Option<Plan> {
    let guard = function.blocks.get(guard_index)?;
    let body = function.blocks.get(body_index)?;
    let body_keys = block_addresses(body, base_slots);
    let guard_last_write = last_write(&guard.instrs);
    for (body_pos, instr) in body.instrs.iter().enumerate() {
        let MirInstr::Load {
            dest: body_dest,
            address,
            ty,
        } = instr
        else {
            continue;
        };
        let Some(key) = body_keys.get(address) else {
            continue;
        };
        if defs.get(body_dest.index()).copied() != Some(1) {
            continue;
        }
        let body_use_count = body_block_uses(body, *body_dest);
        if uses.get(body_dest.index()).copied() != Some(body_use_count) {
            continue;
        }
        if prefix_conflicts(&body.instrs, body_pos, key) {
            continue;
        }
        for (guard_pos, guard_instr) in guard.instrs.iter().enumerate() {
            let MirInstr::Load {
                dest: guard_dest,
                address: guard_address,
                ty: guard_ty,
            } = guard_instr
            else {
                continue;
            };
            if guard_ty != ty || defs.get(guard_dest.index()).copied() != Some(1) {
                continue;
            }
            if !guard_keys
                .get(guard_address)
                .is_some_and(|guard_key| same_key(guard_key, key))
            {
                continue;
            }
            if guard_last_write.is_some_and(|last| last > guard_pos)
                || suffix_redefines(&guard.instrs, guard_pos, key.index)
            {
                continue;
            }
            return Some(Plan {
                body: body_index,
                body_instr: body_pos,
                guard_dest: *guard_dest,
                body_dest: *body_dest,
            });
        }
    }
    None
}

fn same_key(left: &IndexKey, right: &IndexKey) -> bool {
    left.slot == right.slot && left.index == right.index && left.scale == right.scale
}

fn last_write(instrs: &[MirInstr]) -> Option<usize> {
    instrs
        .iter()
        .enumerate()
        .rev()
        .find(|(_, instr)| may_write_memory(instr))
        .map(|(index, _)| index)
}

fn suffix_redefines(instrs: &[MirInstr], position: usize, reg: MirVReg) -> bool {
    instrs
        .iter()
        .skip(position.saturating_add(1))
        .any(|instr| crate::opt::defined_vreg(instr) == Some(reg))
}

fn prefix_conflicts(instrs: &[MirInstr], position: usize, key: &IndexKey) -> bool {
    instrs
        .iter()
        .take(position)
        .any(|instr| may_write_memory(instr) || crate::opt::defined_vreg(instr) == Some(key.index))
}

fn body_block_uses(body: &crate::ir::MirBlock, reg: MirVReg) -> u32 {
    let mut count = 0_u32;
    for instr in &body.instrs {
        for used in instr_uses(instr) {
            if used == reg {
                count = count.saturating_add(1);
            }
        }
    }
    for used in term_uses(body.terminator.as_ref()) {
        if used == reg {
            count = count.saturating_add(1);
        }
    }
    count
}

fn apply_plan(function: &mut MirFunction, plan: &Plan) -> bool {
    let Some(body) = function.blocks.get_mut(plan.body) else {
        return false;
    };
    let Some(load) = body.instrs.get(plan.body_instr) else {
        return false;
    };
    if crate::opt::defined_vreg(load) != Some(plan.body_dest) {
        return false;
    }
    for (index, instr) in body.instrs.iter_mut().enumerate() {
        if index > plan.body_instr {
            replace_instr_uses(instr, plan.body_dest, plan.guard_dest);
        }
    }
    if let Some(terminator) = body.terminator.as_mut() {
        replace_term_uses(terminator, plan.body_dest, plan.guard_dest);
    }
    body.instrs.remove(plan.body_instr);
    true
}
