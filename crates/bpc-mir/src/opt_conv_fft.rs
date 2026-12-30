use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirFunction};
use crate::opt_conv_fft_emit::ConvEmitter;
use crate::opt_conv_fft_match::find_match;
use crate::opt_conv_fft_sites::ConvMatch;
use crate::opt_range::position_ranges;
use crate::opt_string_cfg::{instr_uses, term_uses};
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

const MAX_INSTRS: usize = 40_000;
const MAX_VREGS: usize = 8_000;
const MAX_REWRITES: usize = 2;
const MAX_BLOCK_INSTRS: usize = 2_048;
const VALUE_LIMIT: i64 = 1 << 22;

pub struct Plan {
    block: usize,
    insert_at: usize,
    removed: Vec<usize>,
    a: [MirVReg; 4],
    b: [MirVReg; 4],
    outputs: [MirVReg; 4],
    ty: Ty,
}

pub fn reduce_conv_fft(function: &mut MirFunction) {
    let total: usize = function.blocks.iter().map(|b| b.instrs.len()).sum();
    if total > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        return;
    }
    for _ in 0..MAX_REWRITES {
        if !rewrite_once(function) {
            break;
        }
    }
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

fn is_int(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(IntKind::I64 | IntKind::U64))
}

fn reg_ty(function: &MirFunction, reg: MirVReg) -> Option<&Ty> {
    function.vregs.get(reg.index()).map(|info| &info.ty)
}

fn validate_types(function: &MirFunction, block: &MirBlock, matched: &ConvMatch) -> Option<Ty> {
    let ty = reg_ty(function, matched.outputs[0])?.clone();
    if !is_int(&ty) {
        return None;
    }
    for out in &matched.outputs {
        if reg_ty(function, *out) != Some(&ty) {
            return None;
        }
    }
    for &pos in &matched.removed {
        let instr = block.instrs.get(pos)?;
        let dest = crate::opt::defined_vreg(instr)?;
        if reg_ty(function, dest) != Some(&ty) {
            return None;
        }
        for reg in instr_uses(instr) {
            if reg_ty(function, reg) != Some(&ty) {
                return None;
            }
        }
    }
    for leaf in matched.a.iter().chain(matched.b.iter()) {
        if reg_ty(function, *leaf) != Some(&ty) {
            return None;
        }
    }
    Some(ty)
}

fn local_def_positions(block: &MirBlock) -> HashMap<MirVReg, (usize, usize)> {
    let mut positions: HashMap<MirVReg, (usize, usize)> = HashMap::new();
    for (index, instr) in block.instrs.iter().enumerate() {
        if let Some(dest) = crate::opt::defined_vreg(instr) {
            let entry = positions.entry(dest).or_insert((0, index));
            entry.0 = entry.0.saturating_add(1);
        }
    }
    positions
}

fn validate_ranges(
    function: &MirFunction,
    block_index: usize,
    insert_at: usize,
    matched: &ConvMatch,
) -> Option<()> {
    let ranges = position_ranges(function);
    let row = ranges.get(block_index)?.get(insert_at)?;
    for leaf in matched.a.iter().chain(matched.b.iter()) {
        if let Some(range) = row.get(leaf.index())
            && (range.lo < -VALUE_LIMIT || range.hi > VALUE_LIMIT)
        {
            return None;
        }
    }
    Some(())
}

fn validate_plan(
    function: &MirFunction,
    block_index: usize,
    matched: &ConvMatch,
    defs: &[u32],
    uses: &[u32],
) -> Option<Plan> {
    let block = function.blocks.get(block_index)?;
    if matched.removed.iter().any(|&pos| pos >= block.instrs.len()) {
        return None;
    }
    let unique: HashSet<usize> = matched.removed.iter().copied().collect();
    if unique.len() != 28 || matched.removed.len() != 28 {
        return None;
    }
    let ty = validate_types(function, block, matched)?;
    let mut output_set = HashSet::new();
    for out in matched.outputs {
        if !output_set.insert(out) {
            return None;
        }
    }
    let mut dest_set = HashSet::new();
    for &pos in &matched.removed {
        let instr = block.instrs.get(pos)?;
        let dest = crate::opt::defined_vreg(instr)?;
        if !dest_set.insert(dest) {
            return None;
        }
        if !output_set.contains(&dest) && uses.get(dest.index()).copied() != Some(1) {
            return None;
        }
    }
    let removed_dests = dest_set.clone();
    for out in matched.outputs {
        if !dest_set.contains(&out) {
            return None;
        }
    }
    for leaf in matched.a.iter().chain(matched.b.iter()) {
        if dest_set.contains(leaf) || defs.get(leaf.index()).copied().unwrap_or(0) > 1 {
            return None;
        }
    }
    let min_removed = *matched.removed.iter().min()?;
    let local_defs = local_def_positions(block);
    let mut insert_at = min_removed;
    for leaf in matched.a.iter().chain(matched.b.iter()) {
        if let Some(&(count, position)) = local_defs.get(leaf) {
            if count != 1 {
                return None;
            }
            if position >= insert_at {
                insert_at = position + 1;
            }
        }
    }
    for index in min_removed..insert_at {
        if unique.contains(&index) {
            continue;
        }
        let instr = block.instrs.get(index)?;
        for used in instr_uses(instr) {
            if removed_dests.contains(&used) {
                return None;
            }
        }
    }
    if insert_at > block.instrs.len() {
        return None;
    }
    validate_ranges(function, block_index, insert_at, matched)?;
    Some(Plan {
        block: block_index,
        insert_at,
        removed: matched.removed.clone(),
        a: matched.a,
        b: matched.b,
        outputs: matched.outputs,
        ty,
    })
}

fn rewrite_once(function: &mut MirFunction) -> bool {
    let defs = definition_counts(function);
    let uses = use_counts(function);
    for block_index in 0..function.blocks.len() {
        let Some(block) = function.blocks.get(block_index) else {
            continue;
        };
        if block.instrs.len() > MAX_BLOCK_INSTRS {
            continue;
        }
        let Some(matched) = find_match(block, &defs, &uses) else {
            continue;
        };
        if let Some(plan) = validate_plan(function, block_index, &matched, &defs, &uses) {
            return apply_plan(function, plan);
        }
    }
    false
}
fn apply_plan(function: &mut MirFunction, plan: Plan) -> bool {
    let base = function.vregs.len();
    let mut emitter = ConvEmitter::new(base, plan.ty);
    emitter.emit_conv(&plan.a, &plan.b, &plan.outputs);
    let Some(block) = function.blocks.get_mut(plan.block) else {
        return false;
    };
    if plan.insert_at > block.instrs.len() {
        return false;
    }
    let removed: HashSet<usize> = plan.removed.into_iter().collect();
    let old = std::mem::take(&mut block.instrs);
    let mut kept = Vec::with_capacity(old.len());
    let mut inserted = false;
    for (index, instr) in old.into_iter().enumerate() {
        if index == plan.insert_at {
            kept.append(&mut emitter.instrs);
            inserted = true;
        }
        if !removed.contains(&index) {
            kept.push(instr);
        }
    }
    if !inserted {
        kept.append(&mut emitter.instrs);
    }
    block.instrs = kept;
    function.vregs.extend(emitter.extra);
    true
}
