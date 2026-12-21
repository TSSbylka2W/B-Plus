use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_counts::{definition_counts, use_counts};
use crate::opt_stream_fusion_ops::ValueFacts;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

const MAX_INSTRS: usize = 40_000;
const MAX_VREGS: usize = 8_000;
const MAX_REWRITES: usize = 8;
const MAX_BLOCK_INSTRS: usize = 2_048;

#[derive(Clone, Copy)]
struct MulSite {
    pos: usize,
    dest: MirVReg,
    left: MirVReg,
    right: MirVReg,
}

struct Plan {
    block: usize,
    add_pos: usize,
    removed: Vec<usize>,
    replacement: MirInstr,
}

fn is_int(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(IntKind::I64 | IntKind::U64))
}

fn same_key(a: MirVReg, b: MirVReg, facts: &ValueFacts) -> bool {
    facts.key(a) == facts.key(b)
}

fn same_pair(a: MirVReg, b: MirVReg, c: MirVReg, d: MirVReg, facts: &ValueFacts) -> bool {
    (same_key(a, c, facts) && same_key(b, d, facts))
        || (same_key(a, d, facts) && same_key(b, c, facts))
}

fn is_zero(reg: MirVReg, facts: &ValueFacts) -> bool {
    facts.constant(reg) == Some(0)
}

fn valid_type(function: &MirFunction, ty: &Ty, reg: MirVReg) -> bool {
    function
        .vregs
        .get(reg.index())
        .is_some_and(|info| &info.ty == ty)
}

pub fn reduce_dual_products(function: &mut MirFunction) {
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

fn collect_muls(block: &crate::ir::MirBlock, defs: &[u32]) -> HashMap<MirVReg, MulSite> {
    let mut sites = HashMap::new();
    for (pos, instr) in block.instrs.iter().enumerate() {
        if let MirInstr::Binary {
            dest,
            op: BinaryOp::Multiply,
            left,
            right,
        } = instr
            && defs.get(dest.index()).copied() == Some(1)
        {
            let site = MulSite {
                pos,
                dest: *dest,
                left: *left,
                right: *right,
            };
            sites.insert(*dest, site);
        }
    }
    sites
}

fn removable(site: &MulSite, uses: &[u32], add_pos: usize) -> Option<usize> {
    if site.pos < add_pos && uses.get(site.dest.index()).copied() == Some(1) {
        Some(site.pos)
    } else {
        None
    }
}

fn zero_plan(
    dest: MirVReg,
    p: &MulSite,
    q: &MulSite,
    p_zero: bool,
    q_zero: bool,
    uses: &[u32],
    add_pos: usize,
) -> Option<(MirInstr, Vec<usize>)> {
    if !(p_zero && q_zero) {
        let (kept, dropped) = if p_zero { (q, p) } else { (p, q) };
        let removed = removable(dropped, uses, add_pos)?;
        let copy = MirInstr::Copy {
            dest,
            source: kept.dest,
        };
        return Some((copy, vec![removed]));
    }
    let mut removed = Vec::new();
    if let Some(pos) = removable(p, uses, add_pos) {
        removed.push(pos);
    }
    if let Some(pos) = removable(q, uses, add_pos) {
        removed.push(pos);
    }
    if removed.is_empty() {
        return None;
    }
    let zero = MirInstr::Const {
        dest,
        value: MirConst::Int(0),
    };
    Some((zero, removed))
}

struct DedupContext<'a> {
    function: &'a MirFunction,
    ty: &'a Ty,
    muls: &'a HashMap<MirVReg, MulSite>,
    uses: &'a [u32],
    facts: &'a ValueFacts,
}

fn dedup_plan(
    ctx: &DedupContext<'_>,
    dest: MirVReg,
    p: &MulSite,
    q: &MulSite,
    add_pos: usize,
) -> Option<(MirInstr, Vec<usize>)> {
    if same_pair(p.left, p.right, q.left, q.right, ctx.facts) {
        let removed = removable(q, ctx.uses, add_pos)?;
        let sum = MirInstr::Binary {
            dest,
            op: BinaryOp::Add,
            left: p.dest,
            right: p.dest,
        };
        return Some((sum, vec![removed]));
    }
    let mut earlier: Vec<&MulSite> = ctx
        .muls
        .values()
        .filter(|site| site.pos < add_pos && site.pos != p.pos && site.pos != q.pos)
        .collect();
    earlier.sort_by_key(|site| site.pos);
    for real in earlier {
        let real_dests = [real.dest, real.left, real.right];
        if !real_dests
            .iter()
            .all(|reg| valid_type(ctx.function, ctx.ty, *reg))
        {
            continue;
        }
        let (duplicate, kept) = if same_pair(p.left, p.right, real.left, real.right, ctx.facts) {
            (p, q.dest)
        } else if same_pair(q.left, q.right, real.left, real.right, ctx.facts) {
            (q, p.dest)
        } else {
            continue;
        };
        let removed = removable(duplicate, ctx.uses, add_pos)?;
        let sum = MirInstr::Binary {
            dest,
            op: BinaryOp::Add,
            left: real.dest,
            right: kept,
        };
        return Some((sum, vec![removed]));
    }
    None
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
    let muls = collect_muls(block, defs);
    for (add_pos, instr) in block.instrs.iter().enumerate() {
        let MirInstr::Binary {
            dest,
            op: BinaryOp::Add,
            left,
            right,
        } = instr
        else {
            continue;
        };
        if left == right || defs.get(dest.index()).copied() != Some(1) {
            continue;
        }
        let (Some(p), Some(q)) = (muls.get(left).copied(), muls.get(right).copied()) else {
            continue;
        };
        if p.pos >= add_pos || q.pos >= add_pos || p.pos == q.pos {
            continue;
        }
        let Some(ty) = function.vregs.get(dest.index()).map(|info| info.ty.clone()) else {
            continue;
        };
        if !is_int(&ty) {
            continue;
        }
        let operands = [p.dest, q.dest, p.left, p.right, q.left, q.right];
        if !operands.iter().all(|reg| valid_type(function, &ty, *reg)) {
            continue;
        }
        let p_zero = is_zero(p.left, facts) || is_zero(p.right, facts);
        let q_zero = is_zero(q.left, facts) || is_zero(q.right, facts);
        let result = if p_zero || q_zero {
            zero_plan(*dest, &p, &q, p_zero, q_zero, uses, add_pos)
        } else {
            let ctx = DedupContext {
                function,
                ty: &ty,
                muls: &muls,
                uses,
                facts,
            };
            dedup_plan(&ctx, *dest, &p, &q, add_pos)
        };
        let (replacement, removed) = result?;
        return Some(Plan {
            block: block_index,
            add_pos,
            removed,
            replacement,
        });
    }
    None
}

fn rewrite_once(function: &mut MirFunction) -> bool {
    let defs = definition_counts(function, true);
    let uses = use_counts(function);
    let facts = ValueFacts::build(function);
    for block_index in 0..function.blocks.len() {
        if let Some(plan) = plan_block(function, block_index, &defs, &uses, &facts) {
            return apply_plan(function, plan);
        }
    }
    false
}

fn apply_plan(function: &mut MirFunction, plan: Plan) -> bool {
    let Some(block) = function.blocks.get_mut(plan.block) else {
        return false;
    };
    if plan.add_pos >= block.instrs.len() {
        return false;
    }
    let removed: HashSet<usize> = plan.removed.into_iter().collect();
    if removed.contains(&plan.add_pos) {
        return false;
    }
    let old = std::mem::take(&mut block.instrs);
    let mut kept = Vec::with_capacity(old.len());
    for (index, instr) in old.into_iter().enumerate() {
        if removed.contains(&index) {
            continue;
        }
        kept.push(if index == plan.add_pos {
            plan.replacement.clone()
        } else {
            instr
        });
    }
    block.instrs = kept;
    true
}
