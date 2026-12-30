use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirFunction};
use crate::opt_bilinear_emit::BilinearEmitter;
use crate::opt_bilinear_match::{
    AddSite, Match, MulSite, collect_adds, collect_muls, find_solution,
};
use crate::opt_string_cfg::{instr_uses, term_uses};
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

const MAX_INSTRS: usize = 40_000;
const MAX_VREGS: usize = 8_000;
const MAX_REWRITES: usize = 4;
const MAX_BLOCK_INSTRS: usize = 2_048;

pub struct Plan {
    insert_at: usize,
    removed: Vec<usize>,
    a: [[MirVReg; 2]; 2],
    b: [[MirVReg; 2]; 2],
    outputs: [MirVReg; 4],
    ty: Ty,
}

pub fn reduce_bilinear(function: &mut MirFunction) {
    for _ in 0..MAX_REWRITES {
        if !rewrite_once(function) {
            break;
        }
    }
}

fn rewrite_once(function: &mut MirFunction) -> bool {
    let instr_count: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if instr_count > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        return false;
    }
    let defs = definition_counts(function);
    let uses = use_counts(function);
    for block_index in 0..function.blocks.len() {
        let Some(plan) = plan_block(function, block_index, &defs, &uses) else {
            continue;
        };
        return apply_plan(function, block_index, plan);
    }
    false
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

fn plan_block(
    function: &MirFunction,
    block_index: usize,
    defs: &[u32],
    uses: &[u32],
) -> Option<Plan> {
    let block = function.blocks.get(block_index)?;
    if block.instrs.len() > MAX_BLOCK_INSTRS {
        return None;
    }
    let muls = collect_muls(block);
    if muls.len() > 32 {
        return None;
    }
    let adds = collect_adds(block, &muls);
    let matched = find_solution(&muls, &adds)?;
    validate_plan(function, block, &muls, &adds, &matched, defs, uses)
}

fn validate_plan(
    function: &MirFunction,
    block: &MirBlock,
    muls: &[MulSite],
    adds: &[AddSite],
    matched: &Match,
    defs: &[u32],
    uses: &[u32],
) -> Option<Plan> {
    let mut selected_muls = Vec::with_capacity(8);
    let mut outputs = [MirVReg::new(0); 4];
    let mut removed = Vec::with_capacity(12);
    for cell in 0..4 {
        let add = adds.get(matched.order[cell])?;
        if defs.get(add.dest.index()).copied() != Some(1) {
            return None;
        }
        for &mul_index in &matched.grid[cell / 2][cell % 2] {
            let site = muls.get(mul_index)?;
            if defs.get(site.dest.index()).copied() != Some(1)
                || uses.get(site.dest.index()).copied() != Some(1)
            {
                return None;
            }
            selected_muls.push(site.dest);
            removed.push(site.index);
        }
        outputs[cell] = add.dest;
        removed.push(add.index);
    }
    let leaves = collect_leaves(matched);
    let ty = integer_type(function, outputs[0], &leaves)?;
    validate_removal(&selected_muls, &outputs, &leaves, &removed)?;
    let insert_at = *removed.iter().min()?;
    validate_leaf_definitions(block, &selected_muls, &outputs, &leaves, insert_at)?;
    Some(Plan {
        insert_at,
        removed,
        a: matched.a,
        b: matched.b,
        outputs,
        ty,
    })
}

fn collect_leaves(matched: &Match) -> Vec<MirVReg> {
    let mut leaves = Vec::with_capacity(8);
    for row in &matched.a {
        leaves.extend(row);
    }
    for row in &matched.b {
        leaves.extend(row);
    }
    leaves
}

fn validate_removal(
    selected_muls: &[MirVReg],
    outputs: &[MirVReg; 4],
    leaves: &[MirVReg],
    removed: &[usize],
) -> Option<()> {
    let unique: HashSet<usize> = removed.iter().copied().collect();
    if unique.len() != 12 || removed.len() != 12 {
        return None;
    }
    if outputs
        .iter()
        .any(|dest| leaves.contains(dest) || selected_muls.contains(dest))
    {
        return None;
    }
    Some(())
}

fn validate_leaf_definitions(
    block: &MirBlock,
    selected_muls: &[MirVReg],
    outputs: &[MirVReg; 4],
    leaves: &[MirVReg],
    insert_at: usize,
) -> Option<()> {
    let local_defs = local_def_positions(block);
    for leaf in leaves {
        if selected_muls.contains(leaf) || outputs.contains(leaf) {
            return None;
        }
        if let Some((count, position)) = local_defs.get(leaf)
            && (*count != 1 || *position >= insert_at)
        {
            return None;
        }
    }
    Some(())
}

fn integer_type(function: &MirFunction, output: MirVReg, leaves: &[MirVReg]) -> Option<Ty> {
    let ty = function.vregs.get(output.index())?.ty.clone();
    if !matches!(ty, Ty::Int(IntKind::I64 | IntKind::U64)) {
        return None;
    }
    for leaf in leaves {
        if function.vregs.get(leaf.index())?.ty != ty {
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

fn apply_plan(function: &mut MirFunction, block_index: usize, plan: Plan) -> bool {
    let base = function.vregs.len();
    let mut emitter = BilinearEmitter::new(base, plan.ty);
    emitter.emit_strassen(&plan.a, &plan.b, &plan.outputs);
    let Some(block) = function.blocks.get_mut(block_index) else {
        return false;
    };
    let removed: HashSet<usize> = plan.removed.into_iter().collect();
    let old = std::mem::take(&mut block.instrs);
    let mut kept = Vec::with_capacity(old.len());
    for (index, instr) in old.into_iter().enumerate() {
        if index == plan.insert_at {
            kept.append(&mut emitter.instrs);
        }
        if !removed.contains(&index) {
            kept.push(instr);
        }
    }
    block.instrs = kept;
    function.vregs.extend(emitter.extra);
    true
}
