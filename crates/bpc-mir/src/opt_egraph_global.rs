use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_dom::Dominators;
use crate::opt_egraph::{
    MAX_INSTRS, MAX_VREGS, Plan, apply_plan, definition_counts, eligible_ty, use_counts,
};
use crate::opt_egraph_core::{EGraph, ENode};
use crate::opt_egraph_cost::instrs_latency;
use crate::opt_egraph_emit::extract_and_emit_available;
use crate::opt_egraph_plan::output_list;
use crate::opt_egraph_rules::{MAX_APPLIES, saturate};
use crate::opt_stream_fusion_ops::ValueFacts;
use crate::opt_string_cfg::instr_uses;
use crate::opt_telemetry::{record_applied, record_run, record_skip};
use bpc_parser::ast::UnaryOp;
use bpc_typecheck::Ty;
use std::collections::HashMap;

fn operand_class(
    egraph: &mut EGraph,
    reg: MirVReg,
    classes: &HashMap<MirVReg, usize>,
    facts: &ValueFacts,
    budget: &mut usize,
) -> Option<usize> {
    if let Some(&class) = classes.get(&reg) {
        return Some(egraph.find(class));
    }
    let leaf = egraph.add_node(ENode::Leaf(reg))?;
    if let Some(value) = facts.constant(reg) {
        let constant = egraph.add_node(ENode::Const(value))?;
        egraph.merge(leaf, constant, budget);
        return Some(egraph.find(leaf));
    }
    Some(leaf)
}

fn instr_node(
    instr: &MirInstr,
    egraph: &mut EGraph,
    classes: &HashMap<MirVReg, usize>,
    facts: &ValueFacts,
    budget: &mut usize,
) -> Option<ENode> {
    match instr {
        MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        } => Some(ENode::Const(*bits)),
        MirInstr::Unary {
            op: UnaryOp::BitNot,
            operand,
            ..
        } => Some(ENode::Not(operand_class(
            egraph, *operand, classes, facts, budget,
        )?)),
        MirInstr::Binary {
            op, left, right, ..
        } => Some(ENode::Bin(
            *op,
            operand_class(egraph, *left, classes, facts, budget)?,
            operand_class(egraph, *right, classes, facts, budget)?,
        )),
        _ => None,
    }
}

fn build_whole_graph(
    function: &MirFunction,
    defs: &[u32],
    facts: &ValueFacts,
) -> Option<(EGraph, HashMap<MirVReg, usize>)> {
    let mut egraph = EGraph::new();
    let mut classes: HashMap<MirVReg, usize> = HashMap::new();
    let mut budget = MAX_APPLIES;
    for block in &function.blocks {
        for instr in &block.instrs {
            if eligible_ty(function, instr, defs).is_none() {
                continue;
            }
            if instr_uses(instr)
                .into_iter()
                .any(|reg| defs.get(reg.index()).copied().unwrap_or(0) > 1)
            {
                continue;
            }
            let dest = crate::opt::defined_vreg(instr)?;
            let node = instr_node(instr, &mut egraph, &classes, facts, &mut budget)?;
            let class = egraph.add_node(node)?;
            classes.insert(dest, class);
        }
    }
    Some((egraph, classes))
}

struct GlobalCtx<'a> {
    defs: &'a [u32],
    uses: &'a [u32],
    sites: &'a HashMap<MirVReg, (usize, usize)>,
    dominators: &'a Dominators,
    egraph: EGraph,
    classes: HashMap<MirVReg, usize>,
}

fn plan_run(
    function: &MirFunction,
    ctx: &mut GlobalCtx<'_>,
    block_index: usize,
    start: usize,
    end: usize,
    ty: &Ty,
) -> Option<Plan> {
    let slice = function.blocks.get(block_index)?.instrs.get(start..end)?;
    let outputs = output_list(slice, ctx.uses)?;
    let output_classes: Vec<(MirVReg, usize)> = outputs
        .iter()
        .map(|reg| Some((*reg, *ctx.classes.get(reg)?)))
        .collect::<Option<Vec<_>>>()?;
    let old_cost = instrs_latency(slice);
    let params = &function.params;
    let sites = ctx.sites;
    let dominators = ctx.dominators;
    let allowed = |reg: MirVReg| {
        if params.contains(&reg) {
            return true;
        }
        match sites.get(&reg) {
            Some(&(def_block, def_pos)) => {
                if def_block == block_index {
                    def_pos < start
                } else {
                    dominators.dominates(def_block, block_index)
                }
            }
            None => false,
        }
    };
    let emission = extract_and_emit_available(
        &mut ctx.egraph,
        &output_classes,
        function.vregs.len(),
        ty.clone(),
        &allowed,
    )?;
    let old_len = end.saturating_sub(start);
    let new_len = emission.instrs.len();
    let new_cost = instrs_latency(&emission.instrs);
    if new_len > old_len || (new_len == old_len && new_cost >= old_cost) {
        return None;
    }
    Some(Plan {
        block: block_index,
        start,
        count: old_len,
        emission,
    })
}

fn rewrite_block(function: &mut MirFunction, ctx: &mut GlobalCtx<'_>, block_index: usize) -> u64 {
    let mut position = 0;
    let mut applied = 0;
    loop {
        let Some(block) = function.blocks.get(block_index) else {
            return applied;
        };
        if position >= block.instrs.len() {
            return applied;
        }
        let Some(first_ty) = eligible_ty(function, &block.instrs[position], ctx.defs) else {
            position += 1;
            continue;
        };
        let mut end = position + 1;
        while end < block.instrs.len()
            && eligible_ty(function, &block.instrs[end], ctx.defs) == Some(first_ty.clone())
        {
            end += 1;
        }
        if let Some(plan) = plan_run(function, ctx, block_index, position, end, &first_ty) {
            let emitted = plan.emission.instrs.len();
            if apply_plan(function, plan) {
                position += emitted;
                applied += 1;
                continue;
            }
        }
        position = end;
    }
}

pub fn reduce_egraph_global(function: &mut MirFunction) {
    record_run("egraph");
    let total: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if function.secret {
        record_skip("egraph", "secret");
        return;
    }
    if total > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        record_skip("egraph", "size");
        return;
    }
    let defs = definition_counts(function);
    let uses = use_counts(function);
    let facts = ValueFacts::build(function);
    let mut sites: HashMap<MirVReg, (usize, usize)> = HashMap::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (position, instr) in block.instrs.iter().enumerate() {
            if let Some(dest) = crate::opt::defined_vreg(instr)
                && defs.get(dest.index()).copied() == Some(1)
            {
                sites.insert(dest, (block_index, position));
            }
        }
    }
    let Some((mut egraph, classes)) = build_whole_graph(function, &defs, &facts) else {
        record_skip("egraph", "no_graph");
        return;
    };
    saturate(&mut egraph);
    let dominators = Dominators::compute(function);
    let mut ctx = GlobalCtx {
        defs: &defs,
        uses: &uses,
        sites: &sites,
        dominators: &dominators,
        egraph,
        classes,
    };
    let mut applied = 0_u64;
    for block_index in 0..function.blocks.len() {
        applied += rewrite_block(function, &mut ctx, block_index);
    }
    if applied > 0 {
        record_applied("egraph", applied);
    } else {
        record_skip("egraph", "no_match");
    }
}
