use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirVRegInfo};
use crate::opt_sat::{SatExpr, synthesize_cegis};
use crate::opt_string_cfg::{instr_uses, term_uses};
use crate::opt_superopt_cone::{build_cone, collect_cone, eligible};
use crate::opt_superopt_emit::emit_candidate;
use std::collections::{HashMap, HashSet};

const MAX_INSTRS: usize = 8_000;
const MAX_VREGS: usize = 2_000;
const MAX_REWRITES: usize = 4;
const MAX_REWRITE_CAP: usize = 64;
const MAX_CANDIDATE_COST: usize = 6;
const MAX_BLOCK_INSTRS: usize = 512;

pub struct Plan {
    block: usize,
    removed: Vec<usize>,
    insert_at: usize,
    instrs: Vec<MirInstr>,
    extra: Vec<MirVRegInfo>,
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

pub fn reduce_superopt(function: &mut MirFunction) {
    let total: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if total > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        return;
    }
    let weights = crate::opt_loop::block_weights(function);
    let order = crate::opt_loop::hot_order(&weights);
    let budget = crate::opt_loop::scaled_budget(&weights, MAX_REWRITES, MAX_REWRITE_CAP);
    let mut cache: HashMap<(u32, u8, usize), Option<SatExpr>> = HashMap::new();
    for _ in 0..budget {
        if !rewrite_once(function, &order, &mut cache) {
            break;
        }
    }
}

fn rewrite_once(
    function: &mut MirFunction,
    order: &[usize],
    cache: &mut HashMap<(u32, u8, usize), Option<SatExpr>>,
) -> bool {
    let defs = definition_counts(function);
    let uses = use_counts(function);
    for &block_index in order {
        if let Some(plan) = plan_block(function, block_index, &defs, &uses, cache) {
            return apply_plan(function, plan);
        }
    }
    false
}

fn plan_block(
    function: &MirFunction,
    block_index: usize,
    defs: &[u32],
    uses: &[u32],
    cache: &mut HashMap<(u32, u8, usize), Option<SatExpr>>,
) -> Option<Plan> {
    let block = function.blocks.get(block_index)?;
    if block.instrs.len() > MAX_BLOCK_INSTRS {
        return None;
    }
    let mut local_defs: HashMap<MirVReg, usize> = HashMap::new();
    let mut all_defs: HashMap<MirVReg, (u32, usize)> = HashMap::new();
    for (position, instr) in block.instrs.iter().enumerate() {
        if let Some(dest) = crate::opt::defined_vreg(instr) {
            let entry = all_defs.entry(dest).or_insert((0, position));
            entry.0 = entry.0.saturating_add(1);
            if eligible(instr).is_some() && defs.get(dest.index()).copied() == Some(1) {
                local_defs.insert(dest, position);
            }
        }
    }
    let context = RootContext {
        function,
        block_index,
        local_defs: &local_defs,
        all_defs: &all_defs,
        defs,
        uses,
    };
    for position in 0..block.instrs.len() {
        let Some(root) = eligible(block.instrs.get(position)?) else {
            continue;
        };
        if defs.get(root.index()).copied() != Some(1) {
            continue;
        }
        if let Some(plan) = plan_root(&context, position, root, cache) {
            return Some(plan);
        }
    }
    None
}

struct RootContext<'a> {
    function: &'a MirFunction,
    block_index: usize,
    local_defs: &'a HashMap<MirVReg, usize>,
    all_defs: &'a HashMap<MirVReg, (u32, usize)>,
    defs: &'a [u32],
    uses: &'a [u32],
}

fn plan_root(
    ctx: &RootContext<'_>,
    root_position: usize,
    root: MirVReg,
    cache: &mut HashMap<(u32, u8, usize), Option<SatExpr>>,
) -> Option<Plan> {
    let function = ctx.function;
    let block = function.blocks.get(ctx.block_index)?;
    let (selected, leaves) =
        collect_cone(block, root_position, ctx.local_defs, ctx.defs, ctx.uses)?;
    let insert_at = *selected.first()?;
    for leaf in &leaves {
        if let Some(&(count, position)) = ctx.all_defs.get(leaf) {
            if count != 1 || position >= insert_at {
                return None;
            }
        } else if ctx.defs.get(leaf.index()).copied().unwrap_or(0) > 1 {
            return None;
        }
    }
    let cone = build_cone(function, block, selected, leaves, root)?;
    let max_cost = cone
        .selected
        .len()
        .saturating_sub(1)
        .min(MAX_CANDIDATE_COST);
    let key = (cone.target, cone.nvars, max_cost);
    let candidate = if let Some(cached) = cache.get(&key) {
        cached.clone()
    } else {
        let synthesized = synthesize_cegis(cone.target, cone.nvars, max_cost);
        cache.insert(key, synthesized.clone());
        synthesized
    }?;
    let (instrs, extra) = emit_candidate(
        &candidate,
        root,
        &cone.leaves,
        cone.ty,
        function.vregs.len(),
    )?;
    if instrs.len() >= cone.selected.len() {
        return None;
    }
    Some(Plan {
        block: ctx.block_index,
        removed: cone.selected.into_iter().collect(),
        insert_at,
        instrs,
        extra,
    })
}

fn apply_plan(function: &mut MirFunction, plan: Plan) -> bool {
    let Some(block) = function.blocks.get_mut(plan.block) else {
        return false;
    };
    let removed: HashSet<usize> = plan.removed.into_iter().collect();
    let old = std::mem::take(&mut block.instrs);
    let mut kept = Vec::with_capacity(old.len());
    for (index, instr) in old.into_iter().enumerate() {
        if index == plan.insert_at {
            kept.extend(plan.instrs.iter().cloned());
        }
        if !removed.contains(&index) {
            kept.push(instr);
        }
    }
    block.instrs = kept;
    function.vregs.extend(plan.extra);
    true
}
