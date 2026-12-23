use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_egraph::Plan;
use crate::opt_egraph_core::{EGraph, ENode};
use crate::opt_egraph_emit::extract_and_emit;
use crate::opt_egraph_rules::{MAX_APPLIES, saturate};
use crate::opt_stream_fusion_ops::ValueFacts;
use crate::opt_string_cfg::instr_uses;
use bpc_parser::ast::UnaryOp;
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

pub fn build_graph(
    function: &MirFunction,
    block_index: usize,
    start: usize,
    end: usize,
    inputs: &[MirVReg],
    facts: &ValueFacts,
) -> Option<(EGraph, HashMap<MirVReg, usize>)> {
    let block = function.blocks.get(block_index)?;
    let mut egraph = EGraph::new();
    let mut classes: HashMap<MirVReg, usize> = HashMap::new();
    let mut budget = MAX_APPLIES;
    for reg in inputs {
        let leaf = egraph.add_node(ENode::Leaf(*reg))?;
        let root = if let Some(value) = facts.constant(*reg) {
            let constant = egraph.add_node(ENode::Const(value))?;
            egraph.merge(leaf, constant, &mut budget);
            egraph.find(leaf)
        } else {
            leaf
        };
        classes.insert(*reg, root);
    }
    for instr in block.instrs.get(start..end)? {
        let (dest, node) = match instr {
            MirInstr::Const {
                dest,
                value: MirConst::Int(bits),
            } => (*dest, ENode::Const(*bits)),
            MirInstr::Unary {
                dest,
                op: UnaryOp::BitNot,
                operand,
            } => (*dest, ENode::Not(*classes.get(operand)?)),
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => {
                let a = *classes.get(left)?;
                let b = *classes.get(right)?;
                (*dest, ENode::Bin(*op, a, b))
            }
            _ => return None,
        };
        let class = egraph.add_node(node)?;
        classes.insert(dest, class);
    }
    Some((egraph, classes))
}

fn slice_inputs(
    function: &MirFunction,
    block_index: usize,
    start: usize,
    end: usize,
    defined: &HashSet<MirVReg>,
    defs: &[u32],
    ty: &Ty,
) -> Option<Vec<MirVReg>> {
    let block = function.blocks.get(block_index)?;
    let mut local_defs: HashMap<MirVReg, usize> = HashMap::new();
    for (position, instr) in block.instrs.iter().enumerate() {
        if let Some(dest) = crate::opt::defined_vreg(instr) {
            local_defs.insert(dest, position);
        }
    }
    let mut inputs = HashSet::new();
    for instr in block.instrs.get(start..end)? {
        for reg in instr_uses(instr) {
            if defined.contains(&reg) {
                continue;
            }
            if defs.get(reg.index()).copied().unwrap_or(0) > 1 {
                return None;
            }
            if let Some(&position) = local_defs.get(&reg)
                && position >= start
            {
                return None;
            }
            let matches = function
                .vregs
                .get(reg.index())
                .is_some_and(|info| &info.ty == ty);
            if !matches {
                return None;
            }
            inputs.insert(reg);
        }
    }
    let mut sorted: Vec<MirVReg> = inputs.into_iter().collect();
    sorted.sort_by_key(|reg| reg.index());
    Some(sorted)
}

pub(crate) fn output_list(slice: &[MirInstr], uses: &[u32]) -> Option<Vec<MirVReg>> {
    let mut defined = HashSet::new();
    let mut internal_uses: HashMap<MirVReg, u32> = HashMap::new();
    for instr in slice {
        defined.insert(crate::opt::defined_vreg(instr)?);
    }
    let mut ordered_dests = Vec::new();
    for instr in slice {
        let dest = crate::opt::defined_vreg(instr)?;
        if !ordered_dests.contains(&dest) {
            ordered_dests.push(dest);
        }
        for reg in instr_uses(instr) {
            if defined.contains(&reg) {
                let slot = internal_uses.entry(reg).or_insert(0);
                *slot = slot.saturating_add(1);
            }
        }
    }
    let outputs: Vec<MirVReg> = ordered_dests
        .into_iter()
        .filter(|dest| {
            let total = uses.get(dest.index()).copied().unwrap_or(0);
            let internal = internal_uses.get(dest).copied().unwrap_or(0);
            total > internal
        })
        .collect();
    if outputs.is_empty() {
        return None;
    }
    Some(outputs)
}

pub struct SliceContext<'a> {
    pub function: &'a MirFunction,
    pub defs: &'a [u32],
    pub uses: &'a [u32],
    pub facts: &'a ValueFacts,
}

pub fn plan_slice(
    ctx: &SliceContext<'_>,
    block_index: usize,
    start: usize,
    end: usize,
    ty: &Ty,
) -> Option<Plan> {
    let function = ctx.function;
    let block = function.blocks.get(block_index)?;
    let slice = block.instrs.get(start..end)?;
    let mut defined = HashSet::new();
    for instr in slice {
        defined.insert(crate::opt::defined_vreg(instr)?);
    }
    let outputs = output_list(slice, ctx.uses)?;
    let inputs = slice_inputs(function, block_index, start, end, &defined, ctx.defs, ty)?;
    let (mut egraph, classes) = build_graph(function, block_index, start, end, &inputs, ctx.facts)?;
    saturate(&mut egraph);
    let output_classes: Vec<(MirVReg, usize)> = outputs
        .iter()
        .map(|reg| Some((*reg, *classes.get(reg)?)))
        .collect::<Option<Vec<_>>>()?;
    let emission = extract_and_emit(
        &mut egraph,
        &output_classes,
        function.vregs.len(),
        ty.clone(),
    )?;
    if emission.instrs.len() >= slice.len() {
        return None;
    }
    Some(Plan {
        block: block_index,
        start,
        count: slice.len(),
        emission,
    })
}
