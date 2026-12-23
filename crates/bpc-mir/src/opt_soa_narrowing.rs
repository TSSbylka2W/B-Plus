use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_loop::find_loops;
use crate::opt_string_cfg::{instr_uses, term_uses};
use bpc_typecheck::Ty;
use std::collections::HashMap;

#[derive(Clone, Copy, Eq, PartialEq)]
enum AddrKind {
    Base,
    Offset,
}

struct Plan {
    slot: MirSlotId,
    bytes: u32,
    offsets: Vec<(MirVReg, i64)>,
}

fn type_size(ty: &Ty) -> Option<i64> {
    let bits = match ty {
        Ty::Bool => 8,
        Ty::Int(kind) => kind.bits(),
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) | Ty::String => 64,
        _ => return None,
    };
    let bytes = i64::from(bits / 8);
    matches!(bytes, 1 | 2 | 4 | 8).then_some(bytes)
}

fn hot_blocks(function: &MirFunction) -> Vec<bool> {
    let mut hot = vec![false; function.blocks.len()];
    for region in find_loops(function) {
        for node in region.nodes {
            if let Some(entry) = hot.get_mut(node) {
                *entry = true;
            }
        }
    }
    for (index, block) in function.blocks.iter().enumerate() {
        let self_loop = match block.terminator.as_ref() {
            Some(MirTerminator::Goto(target)) => target.index() == index,
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => then_block.index() == index || else_block.index() == index,
            _ => false,
        };
        if self_loop && let Some(entry) = hot.get_mut(index) {
            *entry = true;
        }
    }
    hot
}

fn def_counts(function: &MirFunction) -> Vec<u32> {
    let mut defs = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        if let Some(count) = defs.get_mut(param.index()) {
            *count = count.saturating_add(1);
        }
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr)
                && let Some(count) = defs.get_mut(dest.index())
            {
                *count = count.saturating_add(1);
            }
        }
    }
    defs
}

fn slot_roots(function: &MirFunction, slot: MirSlotId, defs: &[u32]) -> Option<Vec<MirVReg>> {
    let mut roots = Vec::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::SlotAddr { dest, slot: target } = instr
                && *target == slot
            {
                if defs.get(dest.index()).copied() != Some(1) {
                    return None;
                }
                roots.push(*dest);
            }
        }
    }
    (!roots.is_empty()).then_some(roots)
}

fn propagate(
    function: &MirFunction,
    roots: &[MirVReg],
    defs: &[u32],
) -> Option<HashMap<MirVReg, (i64, AddrKind)>> {
    let mut map: HashMap<MirVReg, (i64, AddrKind)> = roots
        .iter()
        .map(|root| (*root, (0, AddrKind::Base)))
        .collect();
    for _ in 0..8 {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                match instr {
                    MirInstr::Copy { dest, source }
                    | MirInstr::Cast {
                        dest,
                        operand: source,
                        ..
                    } => {
                        if map.contains_key(dest) {
                            continue;
                        }
                        if let Some(&(off, kind)) = map.get(source) {
                            if defs.get(dest.index()).copied() != Some(1) {
                                return None;
                            }
                            map.insert(*dest, (off, kind));
                            changed = true;
                        }
                    }
                    MirInstr::Offset { dest, base, bytes } => {
                        if map.contains_key(dest) {
                            continue;
                        }
                        if let Some(&(off, kind)) = map.get(base) {
                            if *bytes < 0
                                || kind != AddrKind::Base
                                || defs.get(dest.index()).copied() != Some(1)
                            {
                                return None;
                            }
                            map.insert(*dest, (off + bytes, AddrKind::Offset));
                            changed = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        if !changed {
            break;
        }
    }
    Some(map)
}

fn layout_fields(ordered: &[(i64, i64, bool)], old_bytes: i64) -> Option<(HashMap<i64, i64>, i64)> {
    let pinned = ordered.iter().find(|&&(off, _, _)| off == 0).copied();
    let mut rest: Vec<(i64, i64, bool)> = ordered
        .iter()
        .copied()
        .filter(|&(off, _, _)| off != 0)
        .collect();
    rest.sort_by_key(|&(off, _, is_hot)| (!is_hot, off));
    let mut remap: HashMap<i64, i64> = HashMap::new();
    let mut cursor: i64 = pinned.map_or(0, |(off, size, _)| {
        remap.insert(off, 0);
        size
    });
    for (off, size, _) in rest {
        let align = size.min(8);
        let remainder = cursor % align;
        if remainder != 0 {
            cursor += align - remainder;
        }
        remap.insert(off, cursor);
        cursor += size;
    }
    (cursor <= old_bytes).then_some((remap, cursor))
}

fn build_plan(function: &MirFunction, slot: MirSlotId, defs: &[u32], hot: &[bool]) -> Option<Plan> {
    let roots = slot_roots(function, slot, defs)?;
    let map = propagate(function, &roots, defs)?;
    let mut accesses: Vec<(i64, i64, bool)> = Vec::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        let is_hot = hot.get(block_index).copied().unwrap_or(false);
        for instr in &block.instrs {
            for used in instr_uses(instr) {
                if !map.contains_key(&used) {
                    continue;
                }
                let allowed = match instr {
                    MirInstr::Copy { source, .. }
                    | MirInstr::Cast {
                        operand: source, ..
                    } => *source == used,
                    MirInstr::Offset { base, bytes, .. } => *base == used && *bytes >= 0,
                    MirInstr::Load { address, ty, .. } if *address == used => {
                        let (off, _) = map.get(address)?;
                        let size = type_size(ty)?;
                        accesses.push((*off, size, is_hot));
                        true
                    }
                    MirInstr::Store { address, ty, .. } if *address == used => {
                        let (off, _) = map.get(address)?;
                        let size = type_size(ty)?;
                        accesses.push((*off, size, is_hot));
                        true
                    }
                    _ => false,
                };
                if !allowed {
                    return None;
                }
            }
        }
        if term_uses(block.terminator.as_ref())
            .iter()
            .any(|used| map.contains_key(used))
        {
            return None;
        }
    }
    if accesses.is_empty() {
        return None;
    }
    let mut fields: HashMap<i64, (i64, bool)> = HashMap::new();
    for (off, size, is_hot) in accesses {
        let entry = fields.entry(off).or_insert((size, false));
        if entry.0 != size {
            return None;
        }
        entry.1 |= is_hot;
    }
    let mut ordered: Vec<(i64, i64, bool)> = fields
        .iter()
        .map(|(&off, &(size, is_hot))| (off, size, is_hot))
        .collect();
    ordered.sort_by_key(|&(off, _, _)| off);
    for pair in ordered.windows(2) {
        if pair[0].0 + pair[0].1 > pair[1].0 {
            return None;
        }
    }
    let old_bytes = i64::from(function.slots.get(slot.index())?.bytes);
    let (remap, cursor) = layout_fields(&ordered, old_bytes)?;
    let mut changes = Vec::new();
    let mut any = cursor != old_bytes;
    for (dest, &(off, kind)) in &map {
        if matches!(kind, AddrKind::Offset)
            && let Some(&new_off) = remap.get(&off)
        {
            if new_off != off {
                any = true;
            }
            changes.push((*dest, new_off));
        }
    }
    if !any {
        return None;
    }
    Some(Plan {
        slot,
        bytes: u32::try_from(cursor).ok()?,
        offsets: changes,
    })
}

fn apply_plan(function: &mut MirFunction, plan: &Plan) {
    if let Some(slot) = function.slots.get_mut(plan.slot.index()) {
        slot.bytes = plan.bytes;
    }
    let mapping: HashMap<MirVReg, i64> = plan.offsets.iter().copied().collect();
    for block in &mut function.blocks {
        for instr in &mut block.instrs {
            if let MirInstr::Offset { dest, bytes, .. } = instr
                && let Some(&new_off) = mapping.get(dest)
            {
                *bytes = new_off;
            }
        }
    }
}

pub fn narrow_slots(function: &mut MirFunction) -> bool {
    if function.slots.is_empty() {
        return false;
    }
    let defs = def_counts(function);
    let hot = hot_blocks(function);
    let mut plans = Vec::new();
    for slot_index in 0..function.slots.len() {
        let slot = MirSlotId::new(slot_index);
        if let Some(plan) = build_plan(function, slot, &defs, &hot) {
            plans.push(plan);
        }
    }
    if plans.is_empty() {
        return false;
    }
    for plan in &plans {
        apply_plan(function, plan);
    }
    true
}
