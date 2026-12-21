use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_polyhedral_emit::{add_block, push_const, push_copy, push_goto};
use crate::opt_polyhedral_nest::Nest;
use crate::opt_polyhedral_pure::{instrs_defs, instrs_uses, pure_instruction};
use crate::opt_polyhedral_structure::StartValue;
use std::collections::HashSet;

pub fn apply_interchange(function: &mut MirFunction, nest: &Nest, inner: usize) -> bool {
    let (Some(first), Some(second)) = (nest.levels.get(inner), nest.levels.get(inner + 1)) else {
        return false;
    };
    let Some(preheader) = function.blocks.get(first.preheader) else {
        return false;
    };
    if !preheader.instrs.iter().all(pure_instruction)
        || instrs_uses(&preheader.instrs).contains(&second.index)
        || instrs_defs(&preheader.instrs).contains(&second.index)
    {
        return false;
    }
    let Some(second_preheader) = function.blocks.get(second.preheader) else {
        return false;
    };
    let remaining: Vec<MirInstr> = second_preheader
        .instrs
        .iter()
        .enumerate()
        .filter(|(position, _)| *position != second.start_position)
        .map(|(_, instr)| instr.clone())
        .collect();
    let remaining_defs = instrs_defs(&remaining);
    if [first.index, second.index, first.end, second.end]
        .into_iter()
        .any(|reg| remaining_defs.contains(&reg))
    {
        return false;
    }
    if !end_defined_outside_pair(function, nest, inner, first.end)
        || !end_defined_outside_pair(function, nest, inner, second.end)
    {
        return false;
    }
    let Some(reset_first) = clone_preheader(function, first.preheader) else {
        return false;
    };
    let before_second_body = second.body;
    if !remove_start(function, second.preheader, second.start_position) {
        return false;
    }
    push_goto(function, second.preheader, before_second_body);
    rewrite_header(function, second.header, reset_first, first.exit);
    emit_start(function, first.preheader, second.index, second.start);
    push_goto(function, first.preheader, second.header);
    redirect_latch(function, second.latch, first.latch);
    rewrite_header(function, first.header, second.preheader, second.latch);
    true
}

fn end_defined_outside_pair(
    function: &MirFunction,
    nest: &Nest,
    inner: usize,
    reg: MirVReg,
) -> bool {
    let allowed: HashSet<usize> = nest
        .levels
        .iter()
        .take(inner.saturating_add(1))
        .map(|level| level.preheader)
        .collect();
    nest.blocks.iter().all(|&block| {
        allowed.contains(&block)
            || function
                .blocks
                .get(block)
                .is_none_or(|item| !instrs_defs(&item.instrs).contains(&reg))
    })
}

fn clone_preheader(function: &mut MirFunction, preheader: usize) -> Option<usize> {
    let instrs = function.blocks.get(preheader)?.instrs.clone();
    let block = add_block(function, instrs);
    let header = find_goto_target(function, preheader)?;
    push_goto(function, block, header);
    Some(block)
}

fn find_goto_target(function: &MirFunction, block: usize) -> Option<usize> {
    match function.blocks.get(block)?.terminator.as_ref()? {
        MirTerminator::Goto(target) => Some(target.index()),
        _ => None,
    }
}

fn remove_start(function: &mut MirFunction, block: usize, position: usize) -> bool {
    let Some(target) = function.blocks.get_mut(block) else {
        return false;
    };
    if position >= target.instrs.len() {
        return false;
    }
    target.instrs.remove(position);
    true
}

fn emit_start(
    function: &mut MirFunction,
    block: usize,
    dest: crate::ids::MirVReg,
    start: StartValue,
) {
    match start {
        StartValue::Constant(value) => push_const(function, block, dest, value),
        StartValue::Register(source) => push_copy(function, block, dest, source),
    }
}

fn rewrite_header(function: &mut MirFunction, header: usize, yes: usize, no: usize) {
    if let Some(block) = function.blocks.get_mut(header)
        && let Some(MirTerminator::Branch {
            then_block,
            else_block,
            ..
        }) = block.terminator.as_mut()
    {
        *then_block = MirBlockId::new(yes);
        *else_block = MirBlockId::new(no);
    }
}

fn redirect_latch(function: &mut MirFunction, from: usize, to: usize) {
    for block in &mut function.blocks {
        match block.terminator.as_mut() {
            Some(MirTerminator::Goto(target)) if target.index() == from => {
                *target = MirBlockId::new(to);
            }
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => {
                if then_block.index() == from {
                    *then_block = MirBlockId::new(to);
                }
                if else_block.index() == from {
                    *else_block = MirBlockId::new(to);
                }
            }
            _ => {}
        }
    }
}
