use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_egraph_core::op_eligible;
use crate::opt_egraph_emit::Emission;
use crate::opt_egraph_plan::{SliceContext, plan_slice};
use crate::opt_stream_fusion_ops::ValueFacts;
use crate::opt_string_cfg::{instr_uses, term_uses};
use crate::opt_telemetry::{record_applied, record_run, record_skip};
use bpc_parser::ast::UnaryOp;
use bpc_typecheck::{IntKind, Ty};

pub const MAX_INSTRS: usize = 40_000;
pub const MAX_VREGS: usize = 8_000;
const MAX_LIGHT_REWRITES: usize = 8;
const MAX_SLICE: usize = 24;
const MAX_BLOCK_INSTRS: usize = 2_048;

pub struct Plan {
    pub block: usize,
    pub start: usize,
    pub count: usize,
    pub emission: Emission,
}

pub fn reduce_egraph(function: &mut MirFunction) {
    crate::opt_egraph_global::reduce_egraph_global(function);
}

pub fn reduce_egraph_light(function: &mut MirFunction) {
    run_rewrites(function, MAX_LIGHT_REWRITES, MAX_LIGHT_REWRITES, false);
}

fn run_rewrites(function: &mut MirFunction, base: usize, cap: usize, weighted: bool) {
    record_run("egraph");
    let total: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if total > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        record_skip("egraph", "size");
        return;
    }
    let weights = crate::opt_loop::block_weights(function);
    let order = if weighted {
        crate::opt_loop::hot_order(&weights)
    } else {
        (0..function.blocks.len()).collect()
    };
    let budget = if weighted {
        crate::opt_loop::scaled_budget(&weights, base, cap)
    } else {
        base
    };
    let mut applied = 0_u64;
    for _ in 0..budget {
        if !rewrite_once(function, &order) {
            break;
        }
        applied += 1;
    }
    if applied > 0 {
        record_applied("egraph", applied);
    } else {
        record_skip("egraph", "no_match");
    }
}

pub fn definition_counts(function: &MirFunction) -> Vec<u32> {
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

pub fn use_counts(function: &MirFunction) -> Vec<u32> {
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

fn vreg_ty(function: &MirFunction, reg: MirVReg) -> Option<Ty> {
    function.vregs.get(reg.index()).map(|info| info.ty.clone())
}

pub fn eligible_ty(function: &MirFunction, instr: &MirInstr, defs: &[u32]) -> Option<Ty> {
    let dest = crate::opt::defined_vreg(instr)?;
    if defs.get(dest.index()).copied() != Some(1) {
        return None;
    }
    let ty = vreg_ty(function, dest)?;
    if !matches!(ty, Ty::Int(IntKind::I64 | IntKind::U64)) {
        return None;
    }
    match instr {
        MirInstr::Const {
            value: MirConst::Int(_),
            ..
        } => Some(ty),
        MirInstr::Unary {
            op: UnaryOp::BitNot,
            operand,
            ..
        } if vreg_ty(function, *operand) == Some(ty.clone()) => Some(ty),
        MirInstr::Binary {
            op, left, right, ..
        } if op_eligible(*op)
            && vreg_ty(function, *left) == Some(ty.clone())
            && vreg_ty(function, *right) == Some(ty.clone()) =>
        {
            Some(ty)
        }
        _ => None,
    }
}

fn rewrite_once(function: &mut MirFunction, order: &[usize]) -> bool {
    let defs = definition_counts(function);
    let uses = use_counts(function);
    let facts = ValueFacts::build(function);
    for &block_index in order {
        if let Some(plan) = plan_block(function, block_index, &defs, &uses, &facts) {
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
    facts: &ValueFacts,
) -> Option<Plan> {
    let block = function.blocks.get(block_index)?;
    if block.instrs.len() > MAX_BLOCK_INSTRS {
        return None;
    }
    let context = SliceContext {
        function,
        defs,
        uses,
        facts,
    };
    let mut position = 0;
    while position < block.instrs.len() {
        let Some(first_ty) = eligible_ty(function, &block.instrs[position], defs) else {
            position += 1;
            continue;
        };
        let mut end = position + 1;
        while end < block.instrs.len()
            && eligible_ty(function, &block.instrs[end], defs) == Some(first_ty.clone())
        {
            end += 1;
        }
        if end - position >= 2
            && end - position <= MAX_SLICE
            && let Some(plan) = plan_slice(&context, block_index, position, end, &first_ty)
        {
            return Some(plan);
        }
        position = end;
    }
    None
}

pub fn apply_plan(function: &mut MirFunction, plan: Plan) -> bool {
    let Some(block) = function.blocks.get_mut(plan.block) else {
        return false;
    };
    let end = plan.start.saturating_add(plan.count);
    if end > block.instrs.len() {
        return false;
    }
    let mut kept = Vec::with_capacity(block.instrs.len());
    kept.extend(block.instrs.drain(..plan.start));
    kept.extend(plan.emission.instrs);
    kept.extend(block.instrs.drain(plan.count..));
    block.instrs = kept;
    function.vregs.extend(plan.emission.extra);
    true
}
