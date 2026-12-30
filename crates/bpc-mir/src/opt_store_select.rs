use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_select_scan::{
    collect_outside_mentions, predecessor_counts, single_def_consts, speculatable, written_dest,
};
use crate::opt_telemetry::{record_applied, record_run};
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

fn def_counts(function: &MirFunction) -> HashMap<MirVReg, usize> {
    let mut counts: HashMap<MirVReg, usize> = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                *counts.entry(dest).or_insert(0) += 1;
            }
        }
    }
    counts
}

const MAX_ROUNDS: usize = 32;

#[derive(Clone, Copy, Eq, PartialEq)]
enum AddressKey {
    Slot(usize),
    Index {
        slot: usize,
        index: usize,
        scale: u32,
    },
    Offset {
        slot: usize,
        bytes: i64,
    },
}

pub struct Plan {
    head: usize,
    then_index: usize,
    else_index: usize,
    merge: usize,
    condition: MirVReg,
    then_instrs: Vec<MirInstr>,
    else_instrs: Vec<MirInstr>,
}

pub fn select_store_diamonds(function: &mut MirFunction) -> usize {
    record_run("store_select");
    let mut converted = 0_usize;
    for _ in 0..MAX_ROUNDS {
        let Some(plan) = find_plan(function) else {
            break;
        };
        apply(function, plan);
        crate::opt_cfg::remove_unreachable(function);
        converted += 1;
    }
    if converted > 0 {
        record_applied("store_select", converted as u64);
    }
    converted
}

fn find_plan(function: &MirFunction) -> Option<Plan> {
    let predicates = predecessor_counts(function);
    let consts = single_def_consts(function);
    let entry = function.entry.index();
    for (head, block) in function.blocks.iter().enumerate() {
        let Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) = block.terminator
        else {
            continue;
        };
        let then_index = then_block.index();
        let else_index = else_block.index();
        if then_index == else_index
            || then_index == head
            || else_index == head
            || then_index == entry
            || else_index == entry
        {
            continue;
        }
        if predicates.get(then_index).copied().unwrap_or(0) != 1
            || predicates.get(else_index).copied().unwrap_or(0) != 1
        {
            continue;
        }
        let Some((then_merge, then_instrs)) = arm_instrs(function, then_index, &consts) else {
            continue;
        };
        let Some((else_merge, else_instrs)) = arm_instrs(function, else_index, &consts) else {
            continue;
        };
        if then_merge != else_merge
            || then_merge == head
            || then_merge == then_index
            || then_merge == else_index
        {
            continue;
        }
        let Some((then_address, then_ty)) = store_target(&then_instrs) else {
            continue;
        };
        let Some((else_address, else_ty)) = store_target(&else_instrs) else {
            continue;
        };
        if then_ty != else_ty {
            continue;
        }
        let then_key = address_key(&then_instrs, then_address);
        let else_key = address_key(&else_instrs, else_address);
        if then_key.is_none() || then_key != else_key {
            continue;
        }
        return Some(Plan {
            head,
            then_index,
            else_index,
            merge: then_merge,
            condition,
            then_instrs,
            else_instrs,
        });
    }
    None
}

fn arm_instrs(
    function: &MirFunction,
    index: usize,
    consts: &HashMap<MirVReg, u64>,
) -> Option<(usize, Vec<MirInstr>)> {
    let block = function.blocks.get(index)?;
    let Some(MirTerminator::Goto(next)) = block.terminator else {
        return None;
    };
    if block.instrs.is_empty() || !matches!(block.instrs.last(), Some(MirInstr::Store { .. })) {
        return None;
    }
    for instr in &block.instrs[..block.instrs.len() - 1] {
        if !speculatable(instr, consts) || written_dest(instr).is_none() {
            return None;
        }
    }
    Some((next.index(), block.instrs.clone()))
}

fn store_target(instrs: &[MirInstr]) -> Option<(MirVReg, Ty)> {
    match instrs.last() {
        Some(MirInstr::Store { address, ty, .. }) => Some((*address, ty.clone())),
        _ => None,
    }
}

fn address_key(instrs: &[MirInstr], address: MirVReg) -> Option<AddressKey> {
    let mut keys: HashMap<MirVReg, AddressKey> = HashMap::new();
    for instr in instrs {
        match instr {
            MirInstr::SlotAddr { dest, slot } => {
                keys.insert(*dest, AddressKey::Slot(slot.index()));
            }
            MirInstr::Index {
                dest,
                base,
                index,
                scale,
            } => {
                if let Some(AddressKey::Slot(slot)) = keys.get(base) {
                    keys.insert(
                        *dest,
                        AddressKey::Index {
                            slot: *slot,
                            index: index.index(),
                            scale: *scale,
                        },
                    );
                }
            }
            MirInstr::Offset { dest, base, bytes } => {
                if let Some(AddressKey::Slot(slot)) = keys.get(base) {
                    keys.insert(
                        *dest,
                        AddressKey::Offset {
                            slot: *slot,
                            bytes: *bytes,
                        },
                    );
                }
            }
            _ => {}
        }
    }
    keys.get(&address).copied()
}
mod opt_store_select_part1;
pub use self::opt_store_select_part1::*;
