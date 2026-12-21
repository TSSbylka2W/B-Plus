use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirVRegInfo};
use crate::opt_memory_pack_addr::single_consts;
use crate::opt_morton_bits::BitEmitter;
use crate::opt_morton_plan::{Edit, Layout, Pending, QueryEntry, plan_slot};
use crate::opt_morton_query::resolve_queries;
use crate::opt_morton_scan::{SlotState, collect_roles, merge_linked_widths};
use crate::opt_morton_scan_walk::scan_blocks;
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

const MAX_INSTRS: usize = 30_000;
const MAX_VREGS: usize = 6_000;
const MAX_TRACKED_SLOTS: usize = 512;
const MAX_TRANSFORMED_SLOTS: usize = 4;
const MAX_EDITS: usize = 48;

fn linked_groups(links: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let count = links.len();
    let mut seen = vec![false; count];
    let mut groups = Vec::new();
    for start in 0..count {
        if seen.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut group = Vec::new();
        let mut stack = vec![start];
        if let Some(flag) = seen.get_mut(start) {
            *flag = true;
        }
        while let Some(node) = stack.pop() {
            group.push(node);
            if let Some(neighbors) = links.get(node) {
                for &next in neighbors {
                    if let Some(flag) = seen.get_mut(next)
                        && !*flag
                    {
                        *flag = true;
                        stack.push(next);
                    }
                }
            }
        }
        groups.push(group);
    }
    groups
}

fn collect_edits(
    slot_ok: &[bool],
    layouts: &[Option<Layout>],
    pending: &[Vec<Pending>],
    links: &[Vec<usize>],
) -> HashMap<(usize, usize), Edit> {
    let mut edits: HashMap<(usize, usize), Edit> = HashMap::new();
    let mut transformed = 0_usize;
    for group in linked_groups(links) {
        let all_ok = group
            .iter()
            .all(|slot| slot_ok.get(*slot).copied().unwrap_or(false));
        if !all_ok {
            continue;
        }
        let Some(first_layout) = group
            .first()
            .and_then(|slot| layouts.get(*slot).copied().flatten())
        else {
            continue;
        };
        let matching = group
            .iter()
            .all(|slot| layouts.get(*slot).copied().flatten() == Some(first_layout));
        if !matching {
            continue;
        }
        let mut group_edits: Vec<Pending> = Vec::new();
        let mut edited_slots = 0_usize;
        for slot in &group {
            if let Some(list) = pending.get(*slot)
                && !list.is_empty()
            {
                edited_slots = edited_slots.saturating_add(1);
                group_edits.extend(list.iter().copied());
            }
        }
        if group_edits.is_empty() {
            continue;
        }
        if transformed.saturating_add(edited_slots) > MAX_TRANSFORMED_SLOTS
            || edits.len().saturating_add(group_edits.len()) > MAX_EDITS
        {
            continue;
        }
        for entry in group_edits {
            edits.insert((entry.block, entry.pos), entry.edit);
        }
        transformed = transformed.saturating_add(edited_slots);
    }
    edits
}

fn apply_edit(
    edit: Edit,
    instr: MirInstr,
    types: &[Ty],
    out: &mut Vec<MirInstr>,
    extra: &mut Vec<MirVRegInfo>,
    constants: &mut HashMap<u64, MirVReg>,
    vreg_base: usize,
) {
    match (edit, instr) {
        (
            Edit::Offset(bytes),
            MirInstr::Offset { dest, base, .. } | MirInstr::Index { dest, base, .. },
        ) => {
            out.push(MirInstr::Offset { dest, base, bytes });
        }
        (
            Edit::Index { index, bits, dims },
            MirInstr::Index {
                dest, base, scale, ..
            },
        ) => {
            let ty = types
                .get(index.index())
                .cloned()
                .unwrap_or(Ty::Int(IntKind::I64));
            let morton = {
                let mut emitter = BitEmitter {
                    out,
                    extra,
                    base: vreg_base,
                    ty,
                    constants,
                };
                emitter.morton_linear(index, bits, dims)
            };
            out.push(MirInstr::Index {
                dest,
                base,
                index: morton,
                scale,
            });
        }
        (_, other) => out.push(other),
    }
}

fn apply_edits(function: &mut MirFunction, edits: &mut HashMap<(usize, usize), Edit>) -> bool {
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let vreg_base = function.vregs.len();
    let mut extra: Vec<MirVRegInfo> = Vec::new();
    let mut constants: HashMap<u64, MirVReg> = HashMap::new();
    for block_index in 0..function.blocks.len() {
        let Some(block) = function.blocks.get_mut(block_index) else {
            break;
        };
        let old = std::mem::take(&mut block.instrs);
        let mut out = Vec::with_capacity(old.len().saturating_add(64));
        constants.clear();
        for (pos, instr) in old.into_iter().enumerate() {
            let Some(edit) = edits.remove(&(block_index, pos)) else {
                out.push(instr);
                continue;
            };
            apply_edit(
                edit,
                instr,
                &types,
                &mut out,
                &mut extra,
                &mut constants,
                vreg_base,
            );
        }
        block.instrs = out;
    }
    function.vregs.extend(extra);
    true
}

pub fn apply_morton(function: &mut MirFunction) -> bool {
    let instr_count: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if instr_count > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        return false;
    }
    let slot_count = function.slots.len();
    if slot_count == 0 || slot_count > MAX_TRACKED_SLOTS {
        return false;
    }
    let consts = single_consts(function);
    let mut states: Vec<SlotState> = (0..slot_count)
        .map(|_| SlotState {
            rejected: false,
            elem: None,
        })
        .collect();
    let mut roles = HashMap::new();
    collect_roles(function, &mut roles, &mut states);
    let scan = scan_blocks(function, &roles, &mut states);
    merge_linked_widths(&mut states, &scan.links);
    let mut slot_ok: Vec<bool> = states.iter().map(|state| !state.rejected).collect();
    let mut layouts: Vec<Option<Layout>> = vec![None; slot_count];
    let mut pending: Vec<Vec<Pending>> = vec![Vec::new(); slot_count];
    let mut queries: Vec<QueryEntry> = Vec::new();
    for slot in 0..slot_count {
        if !slot_ok.get(slot).copied().unwrap_or(false) {
            continue;
        }
        let planned = match (states.get(slot), pending.get_mut(slot)) {
            (Some(state), Some(list)) => plan_slot(
                function,
                slot,
                state,
                &scan.derived,
                &consts,
                &mut queries,
                list,
            ),
            _ => None,
        };
        if let Some(layout) = planned
            && let Some(entry) = layouts.get_mut(slot)
        {
            *entry = Some(layout);
        } else if let Some(flag) = slot_ok.get_mut(slot) {
            *flag = false;
        }
    }
    resolve_queries(function, &queries, &mut slot_ok, &mut pending);
    let mut edits = collect_edits(&slot_ok, &layouts, &pending, &scan.links);
    if edits.is_empty() {
        return false;
    }
    apply_edits(function, &mut edits)
}
