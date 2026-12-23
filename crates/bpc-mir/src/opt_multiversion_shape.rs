use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_inline::resolve_functions;
use crate::opt_loop::Loop;
use crate::opt_range::Range;
use crate::opt_multiversion_rules::{
    index_update_chain, validate_body, validate_header_setup, validate_latch,
};
use crate::opt_stream_fusion_ops::{ValueFacts, ValueKey};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

const MAX_TRIPS: i128 = 1 << 40;

pub struct LoopPlan {
    pub header: usize,
    pub preheader: usize,
    pub index: MirVReg,
    pub bound: MirVReg,
    pub inclusive: bool,
    pub header_setup: Vec<MirInstr>,
    pub body_instrs: Vec<MirInstr>,
    pub skip_body: HashSet<usize>,
}

struct Compare {
    pos: usize,
    index: MirVReg,
    bound: MirVReg,
    inclusive: bool,
}

pub fn plan_loop(
    function: &MirFunction,
    item: &Loop,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    facts: &ValueFacts,
    ranges: &[Vec<Vec<Range>>],
) -> Result<LoopPlan, &'static str> {
    let preheader = item.preheader.ok_or("shape")?;
    let header = goto_target(function, preheader).ok_or("shape")?;
    if !item.nodes.contains(&header) {
        return Err("shape");
    }
    let (body, latch) = classify_nodes(function, &item.nodes, header)?;
    let condition = header_branch_condition(function, header, body, &item.nodes)?;
    let compare = header_compare(function, header, condition)?;
    if compare.index == compare.bound {
        return Err("shape");
    }
    check_types(function, compare.index, compare.bound)?;
    let header_instrs = function
        .blocks
        .get(header)
        .map_or_else(Vec::new, |block| block.instrs.clone());
    let header_setup = validate_header_setup(
        function,
        &header_instrs,
        compare.pos,
        condition,
        compare.index,
        builtins,
    )?;
    let body_instrs = function
        .blocks
        .get(body)
        .map_or_else(Vec::new, |block| block.instrs.clone());
    let skip_body = if body == latch {
        index_update_chain(&body_instrs, compare.index, facts)?
    } else {
        validate_latch(function, latch, compare.index, facts)?;
        HashSet::new()
    };
    validate_body(&body_instrs, &skip_body)?;
    validate_bound(
        function,
        &compare,
        header,
        body == latch,
        builtins,
        facts,
        ranges,
    )?;
    Ok(LoopPlan {
        header,
        preheader,
        index: compare.index,
        bound: compare.bound,
        inclusive: compare.inclusive,
        header_setup,
        body_instrs,
        skip_body,
    })
}

fn validate_bound(
    function: &MirFunction,
    compare: &Compare,
    header: usize,
    single_body: bool,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    facts: &ValueFacts,
    ranges: &[Vec<Vec<Range>>],
) -> Result<(), &'static str> {
    if length_bound(function, compare.bound, builtins, facts) {
        return Ok(());
    }
    if !single_body && range_bounded(ranges, header, compare.index) {
        return Ok(());
    }
    Err("bound_unproven")
}

fn length_bound(
    function: &MirFunction,
    bound: MirVReg,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    facts: &ValueFacts,
) -> bool {
    let resolved = resolve_functions(function);
    let mut lengths = HashSet::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Call {
                dest: Some(dest),
                callee,
                ..
            } = instr
                && let Some(id) = resolved.get(callee).copied()
                && matches!(
                    builtins.get(&id).copied(),
                    Some(BuiltinFunction::Len | BuiltinFunction::Strlen)
                )
            {
                lengths.insert(*dest);
            }
        }
    }
    match facts.key(bound) {
        ValueKey::Reg(reg) => lengths.contains(&reg),
        ValueKey::Const(_) => false,
    }
}

fn range_bounded(ranges: &[Vec<Vec<Range>>], header: usize, index: MirVReg) -> bool {
    let Some(range) = ranges
        .get(header)
        .and_then(|block| block.first())
        .and_then(|row| row.get(index.index()))
    else {
        return false;
    };
    range.lo <= range.hi && i128::from(range.hi) - i128::from(range.lo) <= MAX_TRIPS
}

fn goto_target(function: &MirFunction, block: usize) -> Option<usize> {
    match function.blocks.get(block)?.terminator.as_ref()? {
        MirTerminator::Goto(target) => Some(target.index()),
        _ => None,
    }
}

fn classify_nodes(
    function: &MirFunction,
    nodes: &[usize],
    header: usize,
) -> Result<(usize, usize), &'static str> {
    let others: Vec<usize> = nodes
        .iter()
        .copied()
        .filter(|node| *node != header)
        .collect();
    match others.as_slice() {
        [body] => {
            if goto_target(function, *body) != Some(header) {
                return Err("shape");
            }
            Ok((*body, *body))
        }
        [first, second] => {
            let first_to_header = goto_target(function, *first) == Some(header);
            let second_to_header = goto_target(function, *second) == Some(header);
            let (latch, body) = if first_to_header && !second_to_header {
                (*first, *second)
            } else if second_to_header && !first_to_header {
                (*second, *first)
            } else {
                return Err("shape");
            };
            if goto_target(function, body) != Some(latch) {
                return Err("shape");
            }
            Ok((body, latch))
        }
        _ => Err("shape"),
    }
}

fn header_branch_condition(
    function: &MirFunction,
    header: usize,
    body: usize,
    nodes: &[usize],
) -> Result<MirVReg, &'static str> {
    let block = function.blocks.get(header).ok_or("shape")?;
    match block.terminator.as_ref() {
        Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) if then_block.index() == body && !nodes.contains(&else_block.index()) => Ok(*condition),
        _ => Err("shape"),
    }
}

fn header_compare(
    function: &MirFunction,
    header: usize,
    condition: MirVReg,
) -> Result<Compare, &'static str> {
    let block = function.blocks.get(header).ok_or("shape")?;
    let mut found = None;
    for (pos, instr) in block.instrs.iter().enumerate() {
        if let MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } = instr
            && *dest == condition
            && matches!(op, BinaryOp::Less | BinaryOp::LessEqual)
        {
            if found.is_some() {
                return Err("header_unsupported");
            }
            found = Some(Compare {
                pos,
                index: *left,
                bound: *right,
                inclusive: *op == BinaryOp::LessEqual,
            });
        }
    }
    found.ok_or("header_unsupported")
}

fn check_types(function: &MirFunction, index: MirVReg, bound: MirVReg) -> Result<(), &'static str> {
    if is_i64(function, index) && is_i64(function, bound) {
        Ok(())
    } else {
        Err("types")
    }
}

fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    matches!(
        function.vregs.get(reg.index()).map(|info| &info.ty),
        Some(Ty::Int(IntKind::I64))
    )
}
