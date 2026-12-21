use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt_dom::Dominators;
use crate::opt_stream_fusion_loops::predecessors;
use crate::opt_stream_fusion_ops::{ValueFacts, ValueKey, instr_dest};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub const MIN_BODY_INSTRUCTIONS: usize = 4;

#[derive(Clone)]
pub struct TileLoop {
    pub header: usize,
    pub preheader: usize,
    pub exit: usize,
    pub index: MirVReg,
    pub op: BinaryOp,
    pub start_key: ValueKey,
    pub end: MirVReg,
    pub hoist_end: bool,
    pub blocks: Vec<usize>,
}

pub fn find_loops(function: &MirFunction, facts: &ValueFacts) -> Vec<TileLoop> {
    let preds = predecessors(function);
    let dominators = Dominators::compute(function);
    let mut loops = Vec::new();
    for header in 0..function.blocks.len() {
        if let Some(info) = analyze(function, header, &preds, &dominators, facts) {
            loops.push(info);
        }
    }
    loops.sort_by_key(|info| info.blocks.len());
    loops
}

fn analyze(
    function: &MirFunction,
    header: usize,
    preds: &[Vec<usize>],
    dominators: &Dominators,
    facts: &ValueFacts,
) -> Option<TileLoop> {
    let block = function.blocks.get(header)?;
    let MirTerminator::Branch {
        condition,
        then_block,
        else_block,
    } = block.terminator.as_ref()?
    else {
        return None;
    };
    let (op, index, end) = header_compare(function, header, *condition)?;
    if !is_i64(function, index) {
        return None;
    }
    let header_preds = preds.get(header)?;
    if header_preds.len() != 2 {
        return None;
    }
    let (latch, preheader) = select_latch(function, header_preds, index, facts)?;
    if count_defs(function, index) != 2 || !goto_target(function, preheader, header) {
        return None;
    }
    let hoist_end = end_available(function, end, header, preheader, dominators)?;
    let start_key = preheader_start(function, preheader, index, facts)?;
    let exit = else_block.index();
    let blocks = loop_blocks(function, then_block.index(), header, latch, exit)?;
    if !has_work(function, &blocks) {
        return None;
    }
    Some(TileLoop {
        header,
        preheader,
        exit,
        index,
        op,
        start_key,
        end,
        hoist_end,
        blocks,
    })
}

fn select_latch(
    function: &MirFunction,
    header_preds: &[usize],
    index: MirVReg,
    facts: &ValueFacts,
) -> Option<(usize, usize)> {
    let first = *header_preds.first()?;
    let second = *header_preds.get(1)?;
    let first_inc = latch_increments(function, first, index, facts);
    let second_inc = latch_increments(function, second, index, facts);
    match (first_inc, second_inc) {
        (true, false) => Some((first, second)),
        (false, true) => Some((second, first)),
        _ => None,
    }
}

fn loop_blocks(
    function: &MirFunction,
    entry: usize,
    header: usize,
    latch: usize,
    exit: usize,
) -> Option<Vec<usize>> {
    let mut seen = vec![false; function.blocks.len()];
    let mut stack = vec![entry];
    let mut blocks = Vec::new();
    while let Some(current) = stack.pop() {
        if current == header || current == exit {
            return None;
        }
        let slot = seen.get_mut(current)?;
        if *slot {
            continue;
        }
        *slot = true;
        blocks.push(current);
        let terminator = function.blocks.get(current)?.terminator.as_ref()?;
        for target in successors(terminator) {
            if target != header {
                if target == exit || target == current {
                    return None;
                }
                stack.push(target);
            }
        }
        if successors(terminator).contains(&header) && current != latch {
            return None;
        }
    }
    blocks.sort_unstable();
    blocks.contains(&latch).then_some(blocks)
}

fn successors(terminator: &MirTerminator) -> Vec<usize> {
    match terminator {
        MirTerminator::Goto(target) => vec![target.index()],
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => vec![then_block.index(), else_block.index()],
        MirTerminator::Return(_) | MirTerminator::Unreachable => Vec::new(),
    }
}

fn has_work(function: &MirFunction, blocks: &[usize]) -> bool {
    let mut count = 0_usize;
    let mut memory = false;
    for &index in blocks {
        let Some(block) = function.blocks.get(index) else {
            continue;
        };
        count += block.instrs.len();
        memory = memory
            || block.instrs.iter().any(|instr| {
                matches!(
                    instr,
                    MirInstr::Load { .. }
                        | MirInstr::LoadBe { .. }
                        | MirInstr::Store { .. }
                        | MirInstr::StoreBe { .. }
                        | MirInstr::MemCopy { .. }
                        | MirInstr::Call { .. }
                )
            });
    }
    count >= MIN_BODY_INSTRUCTIONS && memory
}

fn header_compare(
    function: &MirFunction,
    header: usize,
    condition: MirVReg,
) -> Option<(BinaryOp, MirVReg, MirVReg)> {
    let block = function.blocks.get(header)?;
    let mut found = None;
    for instr in &block.instrs {
        match instr {
            MirInstr::Const { .. } => {}
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } if *dest == condition && matches!(op, BinaryOp::Less | BinaryOp::LessEqual) => {
                if found.is_some() {
                    return None;
                }
                found = Some((*op, *left, *right));
            }
            _ => return None,
        }
    }
    found
}

fn latch_increments(
    function: &MirFunction,
    latch: usize,
    index: MirVReg,
    facts: &ValueFacts,
) -> bool {
    let Some(block) = function.blocks.get(latch) else {
        return false;
    };
    let mut increments = 0_usize;
    for instr in &block.instrs {
        let MirInstr::Binary {
            dest,
            op: BinaryOp::Add,
            left,
            right,
        } = instr
        else {
            continue;
        };
        if *dest == index
            && ((*left == index && facts.constant(*right) == Some(1))
                || (*right == index && facts.constant(*left) == Some(1)))
        {
            increments += 1;
        }
    }
    increments == 1
}

fn preheader_start(
    function: &MirFunction,
    preheader: usize,
    index: MirVReg,
    facts: &ValueFacts,
) -> Option<ValueKey> {
    let block = function.blocks.get(preheader)?;
    let mut found = None;
    for instr in &block.instrs {
        if instr_dest(instr) != Some(index) {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(match instr {
            MirInstr::Const {
                value: MirConst::Int(value),
                ..
            } => ValueKey::Const(*value),
            MirInstr::Copy { source, .. } => facts.key(*source),
            _ => return None,
        });
    }
    found
}

fn goto_target(function: &MirFunction, block: usize, target: usize) -> bool {
    let terminator = function
        .blocks
        .get(block)
        .and_then(|block| block.terminator.as_ref());
    matches!(terminator, Some(MirTerminator::Goto(next)) if next.index() == target)
}

fn count_defs(function: &MirFunction, reg: MirVReg) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| instr_dest(instr) == Some(reg))
        .count()
}

fn end_available(
    function: &MirFunction,
    end: MirVReg,
    header: usize,
    preheader: usize,
    dominators: &Dominators,
) -> Option<bool> {
    if function.params.contains(&end) {
        return Some(false);
    }
    let mut state = 0_u8;
    for (block_index, block) in function.blocks.iter().enumerate() {
        for instr in &block.instrs {
            if instr_dest(instr) != Some(end) {
                continue;
            }
            if block_index == header {
                if state != 0 || !matches!(instr, MirInstr::Const { .. }) {
                    return None;
                }
                state = 2;
            } else {
                if state == 2 || !dominators.dominates(block_index, preheader) {
                    return None;
                }
                state = 1;
            }
        }
    }
    match state {
        2 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    let ty = function.vregs.get(reg.index()).map(|info| &info.ty);
    matches!(ty, Some(Ty::Int(IntKind::I64)))
}
