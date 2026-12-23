use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirFunction, MirInstr, MirTerminator};
use crate::opt_closed_form_body::{analyze_body, guard_live_out, is_i64};
use crate::opt_closed_form_emit::apply;
use crate::opt_stream_fusion_loops::predecessors;
use crate::opt_stream_fusion_ops::ValueFacts;
use bpc_parser::ast::BinaryOp;

const MAX_ROUNDS: usize = 8;

#[derive(Clone, Copy)]
pub struct Poly {
    pub constant: i128,
    pub linear: i128,
    pub quadratic: i128,
}

pub struct Shape {
    pub preheader: usize,
    pub exit: usize,
    pub index: MirVReg,
    pub end: MirVReg,
    pub inclusive: bool,
    pub sum: MirVReg,
    pub subtract: bool,
    pub value: Poly,
}

pub fn reduce_closed_form(function: &mut MirFunction) {
    for _ in 0..MAX_ROUNDS {
        if !reduce_once(function) {
            break;
        }
        crate::opt_cfg::remove_unreachable(function);
    }
}

fn reduce_once(function: &mut MirFunction) -> bool {
    let facts = ValueFacts::build(function);
    let preds = predecessors(function);
    for header in 0..function.blocks.len() {
        if let Some(shape) = analyze(function, header, &preds, &facts)
            && apply(function, &shape)
        {
            return true;
        }
    }
    false
}

fn analyze(
    function: &MirFunction,
    header: usize,
    preds: &[Vec<usize>],
    facts: &ValueFacts,
) -> Option<Shape> {
    let (inclusive, index, end, body, exit) = header_loop(function, header)?;
    if !is_i64(function, index) || !is_i64(function, end) {
        return None;
    }
    let (latch, loop_blocks) = loop_latch(function, body, header)?;
    let header_preds = preds.get(header)?;
    if header_preds.len() != 2 || !header_preds.contains(&latch) {
        return None;
    }
    let preheader = if header_preds[0] == latch {
        header_preds[1]
    } else {
        header_preds[0]
    };
    if preheader == header || loop_blocks.contains(&preheader) || preheader == exit {
        return None;
    }
    if !goto_target(function, preheader, header) {
        return None;
    }
    let mut instrs = Vec::new();
    for index in &loop_blocks {
        let block = function.blocks.get(*index)?;
        if !pure_body(block) {
            return None;
        }
        instrs.extend(block.instrs.iter());
    }
    let (_step, sum, subtract, value) = analyze_body(function, &instrs, index, facts)?;
    guard_live_out(function, &loop_blocks, index, sum, exit)?;
    Some(Shape {
        preheader,
        exit,
        index,
        end,
        inclusive,
        sum,
        subtract,
        value,
    })
}

pub fn header_loop(
    function: &MirFunction,
    header: usize,
) -> Option<(bool, MirVReg, MirVReg, usize, usize)> {
    let block = function.blocks.get(header)?;
    let Some(MirTerminator::Branch {
        condition,
        then_block,
        else_block,
    }) = block.terminator.as_ref()
    else {
        return None;
    };
    let mut found = None;
    for instr in &block.instrs {
        let MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } = instr
        else {
            if matches!(instr, MirInstr::Const { .. } | MirInstr::Copy { .. }) {
                continue;
            }
            return None;
        };
        if *dest != *condition || !matches!(op, BinaryOp::Less | BinaryOp::LessEqual) {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some((*op == BinaryOp::LessEqual, *left, *right));
    }
    let (inclusive, index, end) = found?;
    let body = then_block.index();
    if body == header {
        return None;
    }
    Some((inclusive, index, end, body, else_block.index()))
}

pub fn loop_latch(
    function: &MirFunction,
    body: usize,
    header: usize,
) -> Option<(usize, Vec<usize>)> {
    if body == header {
        return None;
    }
    if goto_target(function, body, header) {
        return Some((body, vec![body]));
    }
    let MirTerminator::Goto(next) = function.blocks.get(body)?.terminator.as_ref()? else {
        return None;
    };
    let latch = next.index();
    if latch == body || latch == header || !goto_target(function, latch, header) {
        return None;
    }
    Some((latch, vec![body, latch]))
}

pub fn goto_target(function: &MirFunction, block: usize, target: usize) -> bool {
    matches!(
        function
            .blocks
            .get(block)
            .and_then(|block| block.terminator.as_ref()),
        Some(MirTerminator::Goto(next)) if next.index() == target
    )
}

pub fn pure_body(block: &MirBlock) -> bool {
    block.instrs.iter().all(|instr| {
        matches!(
            instr,
            MirInstr::Const { .. }
                | MirInstr::Copy { .. }
                | MirInstr::Binary {
                    op: BinaryOp::Add
                        | BinaryOp::Subtract
                        | BinaryOp::Multiply
                        | BinaryOp::ShiftLeft,
                    ..
                }
        )
    })
}
