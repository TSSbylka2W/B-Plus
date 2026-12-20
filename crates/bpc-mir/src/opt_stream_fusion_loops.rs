use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt_stream_fusion_ops::{ValueFacts, ValueKey, instr_dest};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

#[derive(Clone)]
pub struct LoopInfo {
    pub header: usize,
    pub preheader: usize,
    pub body: usize,
    pub latch: usize,
    pub exit: usize,
    pub index: MirVReg,
    pub op: BinaryOp,
    pub start_key: ValueKey,
    pub end_key: ValueKey,
}

pub fn predecessors(function: &MirFunction) -> Vec<Vec<usize>> {
    let mut preds = vec![Vec::new(); function.blocks.len()];
    for (index, block) in function.blocks.iter().enumerate() {
        let Some(terminator) = block.terminator.as_ref() else {
            continue;
        };
        let mut add = |target: MirBlockId| {
            if let Some(list) = preds.get_mut(target.index()) {
                list.push(index);
            }
        };
        match terminator {
            MirTerminator::Goto(target) => add(*target),
            MirTerminator::Branch {
                then_block,
                else_block,
                ..
            } => {
                add(*then_block);
                add(*else_block);
            }
            MirTerminator::Return(_) | MirTerminator::Unreachable => {}
        }
    }
    for list in &mut preds {
        list.sort_unstable();
        list.dedup();
    }
    preds
}

pub fn analyze_loops(
    function: &MirFunction,
    preds: &[Vec<usize>],
    facts: &ValueFacts,
) -> Vec<LoopInfo> {
    let mut loops = Vec::new();
    for header in 0..function.blocks.len() {
        if let Some(info) = analyze_loop(function, header, preds, facts) {
            loops.push(info);
        }
    }
    loops
}

fn analyze_loop(
    function: &MirFunction,
    header: usize,
    preds: &[Vec<usize>],
    facts: &ValueFacts,
) -> Option<LoopInfo> {
    let block = function.blocks.get(header)?;
    let Some(MirTerminator::Branch {
        condition,
        then_block,
        else_block,
    }) = block.terminator.as_ref()
    else {
        return None;
    };
    let body = then_block.index();
    let exit = else_block.index();
    let (op, index, end) = header_compare(function, header, *condition)?;
    if !is_i64(function, index) {
        return None;
    }
    let latch = match function.blocks.get(body)?.terminator.as_ref()? {
        MirTerminator::Goto(target) => target.index(),
        _ => return None,
    };
    let header_preds = preds.get(header)?;
    if header_preds.len() != 2 || !header_preds.contains(&latch) {
        return None;
    }
    let preheader = if header_preds[0] == latch {
        header_preds[1]
    } else {
        header_preds[0]
    };
    if !distinct_loop_blocks(header, body, latch, preheader, exit) {
        return None;
    }
    if preds.get(body).map(Vec::as_slice) != Some(&[header][..])
        || preds.get(latch).map(Vec::as_slice) != Some(&[body][..])
    {
        return None;
    }
    if !goto_target(function, latch, header) || !goto_target(function, preheader, header) {
        return None;
    }
    if !latch_increments(function, latch, index, facts) {
        return None;
    }
    let start_key = preheader_start(function, preheader, index, facts)?;
    if count_defs(function, index) != 2 {
        return None;
    }
    Some(LoopInfo {
        header,
        preheader,
        body,
        latch,
        exit,
        index,
        op,
        start_key,
        end_key: facts.key(end),
    })
}

fn distinct_loop_blocks(
    header: usize,
    body: usize,
    latch: usize,
    preheader: usize,
    exit: usize,
) -> bool {
    let blocks = [header, body, latch, preheader, exit];
    for (index, block) in blocks.iter().enumerate() {
        if blocks[index + 1..].contains(block) {
            return false;
        }
    }
    true
}

fn goto_target(function: &MirFunction, block: usize, target: usize) -> bool {
    matches!(
        function
            .blocks
            .get(block)
            .and_then(|block| block.terminator.as_ref()),
        Some(MirTerminator::Goto(next)) if next.index() == target
    )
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
    if block.instrs.len() != 1 {
        return false;
    }
    let MirInstr::Binary {
        dest,
        op: BinaryOp::Add,
        left,
        right,
    } = &block.instrs[0]
    else {
        return false;
    };
    *dest == index
        && ((*left == index && facts.constant(*right) == Some(1))
            || (*right == index && facts.constant(*left) == Some(1)))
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

fn count_defs(function: &MirFunction, reg: MirVReg) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| instr_dest(instr) == Some(reg))
        .count()
}

fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    matches!(
        function.vregs.get(reg.index()).map(|info| &info.ty),
        Some(Ty::Int(IntKind::I64))
    )
}
