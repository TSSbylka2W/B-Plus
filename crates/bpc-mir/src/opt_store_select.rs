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

struct Plan {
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

fn apply(function: &mut MirFunction, plan: Plan) {
    let condition_ty = function
        .vregs
        .get(plan.condition.index())
        .map_or(Ty::Bool, |info| info.ty.clone());
    let forbidden = [plan.head, plan.then_index, plan.else_index];
    let mentioned =
        collect_outside_mentions(function, &forbidden, &[plan.then_index], &[plan.else_index]);
    let mut old_dests: HashSet<MirVReg> = HashSet::new();
    for instr in plan
        .then_instrs
        .iter()
        .chain(plan.else_instrs.iter())
        .take_while(|instr| !matches!(instr, MirInstr::Store { .. }))
    {
        if let Some(dest) = written_dest(instr)
            && mentioned.contains(&dest)
        {
            old_dests.insert(dest);
        }
    }
    let snapshot = old_dests
        .contains(&plan.condition)
        .then(|| alloc_vreg(function, condition_ty));
    let counts = def_counts(function);
    let mut then_map = HashMap::new();
    let mut then_renamed = rename_branch(function, plan.then_instrs, &counts, &mut then_map);
    let mut else_map = HashMap::new();
    let mut else_renamed = rename_branch(function, plan.else_instrs, &counts, &mut else_map);
    let condition = snapshot.unwrap_or(plan.condition);
    let Some(MirInstr::Store {
        address: then_address,
        value: then_value,
        ty,
    }) = then_renamed.pop()
    else {
        return;
    };
    let Some(MirInstr::Store {
        value: else_value, ..
    }) = else_renamed.pop()
    else {
        return;
    };
    let mut ordered: Vec<MirVReg> = old_dests.into_iter().collect();
    ordered.sort_by_key(|reg| reg.index());
    let mut selects = Vec::with_capacity(ordered.len());
    let mut copies = Vec::with_capacity(ordered.len());
    for dest in ordered {
        let then_pick = then_map.get(&dest).copied().unwrap_or(dest);
        let else_pick = else_map.get(&dest).copied().unwrap_or(dest);
        let ty = function
            .vregs
            .get(dest.index())
            .map_or(Ty::Any, |info| info.ty.clone());
        let merged = alloc_vreg(function, ty);
        selects.push(MirInstr::Select {
            dest: merged,
            condition,
            then_value: then_pick,
            else_value: else_pick,
        });
        copies.push(MirInstr::Copy {
            dest,
            source: merged,
        });
    }
    let value_ty = function
        .vregs
        .get(then_value.index())
        .map_or_else(|| ty.clone(), |info| info.ty.clone());
    let merged_value = alloc_vreg(function, value_ty);
    let Some(head) = function.blocks.get_mut(plan.head) else {
        return;
    };
    if let Some(snapshot) = snapshot {
        head.instrs.push(MirInstr::Copy {
            dest: snapshot,
            source: plan.condition,
        });
    }
    head.instrs.extend(then_renamed);
    head.instrs.extend(else_renamed);
    head.instrs.extend(selects);
    head.instrs.push(MirInstr::Select {
        dest: merged_value,
        condition,
        then_value,
        else_value,
    });
    head.instrs.push(MirInstr::Store {
        address: then_address,
        value: merged_value,
        ty,
    });
    head.instrs.extend(copies);
    head.terminator = Some(MirTerminator::Goto(crate::ids::MirBlockId::new(plan.merge)));
}

fn rename_branch(
    function: &mut MirFunction,
    instrs: Vec<MirInstr>,
    counts: &HashMap<MirVReg, usize>,
    map: &mut HashMap<MirVReg, MirVReg>,
) -> Vec<MirInstr> {
    let mut renamed = Vec::with_capacity(instrs.len());
    for mut instr in instrs {
        remap_reads(&mut instr, map);
        let Some(old_dest) = written_dest(&instr) else {
            renamed.push(instr);
            continue;
        };
        if counts.get(&old_dest).copied().unwrap_or(0) == 1 {
            renamed.push(instr);
            continue;
        }
        let ty = function
            .vregs
            .get(old_dest.index())
            .map_or(Ty::Any, |info| info.ty.clone());
        let fresh = alloc_vreg(function, ty);
        map.insert(old_dest, fresh);
        if let Some(slot) = last_dest_slot(&mut instr) {
            *slot = fresh;
        }
        renamed.push(instr);
    }
    renamed
}

fn alloc_vreg(function: &mut MirFunction, ty: Ty) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty,
        unique: false,
        disjoint: false,
    });
    id
}

fn remap(reg: &mut MirVReg, map: &HashMap<MirVReg, MirVReg>) {
    if let Some(replacement) = map.get(reg) {
        *reg = *replacement;
    }
}

fn remap_reads(instr: &mut MirInstr, map: &HashMap<MirVReg, MirVReg>) {
    match instr {
        MirInstr::Copy { source, .. } => remap(source, map),
        MirInstr::Binary { left, right, .. } => {
            remap(left, map);
            remap(right, map);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => remap(operand, map),
        MirInstr::Offset { base, .. } => remap(base, map),
        MirInstr::Index { base, index, .. } => {
            remap(base, map);
            remap(index, map);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            remap(condition, map);
            remap(then_value, map);
            remap(else_value, map);
        }
        _ => {}
    }
}

fn last_dest_slot(instr: &mut MirInstr) -> Option<&mut MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Select { dest, .. } => Some(dest),
        _ => None,
    }
}
