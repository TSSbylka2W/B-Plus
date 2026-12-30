use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_contraction_addr::{Addr, analyze, has_aliasing_read, unsafe_slots};
use crate::opt_stream_fusion_ops::{instr_dest, rewrite_operands};
use std::collections::{HashMap, HashSet};

const MAX_CONTRACTIONS: usize = 16;

pub struct Plan {
    replacements: Vec<(MirVReg, MirVReg)>,
    removed_loads: HashSet<usize>,
}

pub fn contract_arrays(function: &mut MirFunction) {
    for _ in 0..MAX_CONTRACTIONS {
        if !contract_once(function) {
            break;
        }
    }
}

fn contract_once(function: &mut MirFunction) -> bool {
    let addrs = analyze(function);
    let unsafe_slots = unsafe_slots(function, &addrs);
    let candidates = load_candidates(function, &addrs);
    let slots: Vec<MirSlotId> = candidates.keys().copied().collect();
    for slot in slots {
        if unsafe_slots.contains(&slot) || has_aliasing_read(function, &addrs, slot) {
            continue;
        }
        let positions = &candidates[&slot];
        let Some(&(block, _)) = positions.first() else {
            continue;
        };
        if positions.iter().any(|(candidate, _)| *candidate != block) {
            continue;
        }
        let Some(plan) = plan_block(function, &addrs, slot, block, positions) else {
            continue;
        };
        apply(function, &addrs, slot, block, &plan);
        return true;
    }
    false
}

fn load_candidates(
    function: &MirFunction,
    addrs: &HashMap<MirVReg, Addr>,
) -> HashMap<MirSlotId, Vec<(usize, usize)>> {
    let mut candidates: HashMap<MirSlotId, Vec<(usize, usize)>> = HashMap::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (position, instr) in block.instrs.iter().enumerate() {
            let MirInstr::Load { address, .. } = instr else {
                continue;
            };
            if let Some(addr) = addrs.get(address) {
                candidates
                    .entry(addr.root)
                    .or_default()
                    .push((block_index, position));
            }
        }
    }
    candidates
}

fn plan_block(
    function: &MirFunction,
    addrs: &HashMap<MirVReg, Addr>,
    slot: MirSlotId,
    block: usize,
    positions: &[(usize, usize)],
) -> Option<Plan> {
    let block = function.blocks.get(block)?;
    let loads: HashSet<usize> = positions.iter().map(|(_, position)| *position).collect();
    let mut last_store: Option<(Addr, MirVReg, usize, bpc_typecheck::Ty)> = None;
    let mut replacements = Vec::new();
    let mut removed_loads = HashSet::new();
    for (position, instr) in block.instrs.iter().enumerate() {
        match instr {
            MirInstr::Store { address, value, ty } => {
                if addrs.get(address).is_some_and(|addr| addr.root == slot) {
                    let addr = addrs.get(address)?.clone();
                    last_store = Some((addr, *value, position, ty.clone()));
                }
            }
            MirInstr::StoreBe { address, .. } if rooted(addrs, *address, slot) => {
                last_store = None;
            }
            MirInstr::Zero { address, .. } if rooted(addrs, *address, slot) => {
                last_store = None;
            }
            MirInstr::MemCopy { dest, .. } if rooted(addrs, *dest, slot) => {
                last_store = None;
            }
            MirInstr::Load { dest, address, ty } if loads.contains(&position) => {
                let addr = addrs.get(address)?;
                let (stored_addr, value, store_position, stored_ty) = last_store.as_ref()?;
                if stored_addr != addr || stored_ty != ty {
                    return None;
                }
                if block.instrs[store_position + 1..position]
                    .iter()
                    .any(|instr| instr_dest(instr) == Some(*value))
                {
                    return None;
                }
                replacements.push((*dest, *value));
                removed_loads.insert(position);
            }
            _ => {}
        }
    }
    if removed_loads.len() != loads.len() || replacements.is_empty() {
        return None;
    }
    Some(Plan {
        replacements,
        removed_loads,
    })
}

fn rooted(addrs: &HashMap<MirVReg, Addr>, reg: MirVReg, slot: MirSlotId) -> bool {
    addrs.get(&reg).is_some_and(|addr| addr.root == slot)
}

fn apply(
    function: &mut MirFunction,
    addrs: &HashMap<MirVReg, Addr>,
    slot: MirSlotId,
    target: usize,
    plan: &Plan,
) {
    for (block_index, block) in function.blocks.iter_mut().enumerate() {
        let old = std::mem::take(&mut block.instrs);
        let mut kept = Vec::with_capacity(old.len());
        for (position, mut instr) in old.into_iter().enumerate() {
            if block_index == target && plan.removed_loads.contains(&position) {
                continue;
            }
            if writes_slot(&instr, addrs, slot) {
                continue;
            }
            for (from, to) in &plan.replacements {
                rewrite_operands(&mut instr, *from, *to);
            }
            kept.push(instr);
        }
        block.instrs = kept;
        rewrite_terminator(block.terminator.as_mut(), &plan.replacements);
    }
}

fn writes_slot(instr: &MirInstr, addrs: &HashMap<MirVReg, Addr>, slot: MirSlotId) -> bool {
    match instr {
        MirInstr::Store { address, .. } | MirInstr::StoreBe { address, .. } => {
            rooted(addrs, *address, slot)
        }
        MirInstr::Zero { address, .. } => rooted(addrs, *address, slot),
        MirInstr::MemCopy { dest, .. } => rooted(addrs, *dest, slot),
        _ => false,
    }
}

fn rewrite_terminator(terminator: Option<&mut MirTerminator>, replacements: &[(MirVReg, MirVReg)]) {
    let Some(terminator) = terminator else {
        return;
    };
    let replace = |reg: &mut MirVReg| {
        if let Some((_, to)) = replacements.iter().find(|(from, _)| from == reg) {
            *reg = *to;
        }
    };
    match terminator {
        MirTerminator::Branch { condition, .. } => replace(condition),
        MirTerminator::Return(Some(value)) => replace(value),
        _ => {}
    }
}
