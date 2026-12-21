use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartValue {
    Constant(i64),
    Register(MirVReg),
}

pub struct Basic {
    pub header: usize,
    pub preheader: usize,
    pub latch: usize,
    pub index: MirVReg,
    pub end: MirVReg,
    pub start: StartValue,
    pub start_position: usize,
    pub then_block: usize,
    pub else_block: usize,
}

pub fn parse_chain(
    function: &MirFunction,
    preds: &[Vec<usize>],
    header: usize,
) -> Option<Vec<Basic>> {
    let header_preds = preds.get(header)?;
    if header_preds.len() != 2 {
        return None;
    }
    let first_preheader = *header_preds.first()?;
    let first_latch = *header_preds.get(1)?;
    let mut pending = parse_basic(function, preds, header, first_preheader, first_latch)
        .or_else(|| parse_basic(function, preds, header, first_latch, first_preheader))?;
    let mut basics = Vec::new();
    loop {
        let then_block = pending.then_block;
        let target = match function.blocks.get(then_block)?.terminator.as_ref()? {
            MirTerminator::Goto(target) => target.index(),
            _ => return None,
        };
        if target == pending.latch {
            basics.push(pending);
            return Some(basics);
        }
        let next_latch = other_predecessor(preds, target, then_block)?;
        let inner = parse_basic(function, preds, target, then_block, next_latch)?;
        basics.push(pending);
        pending = inner;
    }
}

fn other_predecessor(preds: &[Vec<usize>], header: usize, preheader: usize) -> Option<usize> {
    let list = preds.get(header)?;
    if list.len() != 2 {
        return None;
    }
    let first = *list.first()?;
    let second = *list.get(1)?;
    if first == preheader {
        Some(second)
    } else if second == preheader {
        Some(first)
    } else {
        None
    }
}

fn parse_basic(
    function: &MirFunction,
    preds: &[Vec<usize>],
    header: usize,
    preheader: usize,
    latch: usize,
) -> Option<Basic> {
    let header_block = function.blocks.get(header)?;
    let MirTerminator::Branch {
        condition,
        then_block,
        else_block,
    } = header_block.terminator.as_ref()?
    else {
        return None;
    };
    let (index, end) = parse_header_compare(header_block, *condition)?;
    if end_from_select(function, end) {
        return None;
    }
    if !is_i64(function, index) || !is_i64(function, end) {
        return None;
    }
    if preheader == latch || preheader == header || latch == header {
        return None;
    }
    if !goto_target(function, preheader, header) || !goto_target(function, latch, header) {
        return None;
    }
    let then_index = then_block.index();
    let else_index = else_block.index();
    if then_index == header
        || then_index == preheader
        || then_index == latch
        || else_index == header
        || else_index == preheader
        || else_index == latch
        || then_index == else_index
    {
        return None;
    }
    if preds.get(then_index).map(Vec::as_slice) != Some(&[header][..]) {
        return None;
    }
    let _step_one = parse_latch(function, latch, index, header)?;
    let (start, start_position) = parse_start(function, preheader, index)?;
    Some(Basic {
        header,
        preheader,
        latch,
        index,
        end,
        start,
        start_position,
        then_block: then_index,
        else_block: else_index,
    })
}

fn end_from_select(function: &MirFunction, reg: MirVReg) -> bool {
    function.blocks.iter().any(|block| {
        block.instrs.iter().any(|instr| {
            matches!(
                instr,
                MirInstr::Select { dest, .. } if *dest == reg
            )
        })
    })
}

fn parse_header_compare(block: &MirBlock, condition: MirVReg) -> Option<(MirVReg, MirVReg)> {
    let mut compare = None;
    for instr in &block.instrs {
        match instr {
            MirInstr::Const { .. } => {}
            MirInstr::Binary {
                dest,
                op: BinaryOp::Less,
                left,
                right,
            } if *dest == condition && compare.is_none() => {
                compare = Some((*left, *right));
            }
            _ => return None,
        }
    }
    compare
}

fn parse_latch(
    function: &MirFunction,
    latch: usize,
    index: MirVReg,
    header: usize,
) -> Option<MirVReg> {
    let block = function.blocks.get(latch)?;
    if !goto_target(function, latch, header) || block.instrs.len() != 1 {
        return None;
    }
    let MirInstr::Binary {
        dest,
        op: BinaryOp::Add,
        left,
        right,
    } = block.instrs.first()?
    else {
        return None;
    };
    if *dest != index {
        return None;
    }
    let step = if *left == index {
        *right
    } else if *right == index {
        *left
    } else {
        return None;
    };
    if step == index || !header_defines_one(function, header, step) {
        return None;
    }
    Some(step)
}

fn header_defines_one(function: &MirFunction, header: usize, reg: MirVReg) -> bool {
    function.blocks.get(header).is_some_and(|block| {
        block.instrs.iter().any(|instr| {
            matches!(
                instr,
                MirInstr::Const {
                    dest,
                    value: MirConst::Int(1)
                } if *dest == reg
            )
        })
    })
}

fn parse_start(
    function: &MirFunction,
    preheader: usize,
    index: MirVReg,
) -> Option<(StartValue, usize)> {
    let block = function.blocks.get(preheader)?;
    let mut found = None;
    for (position, instr) in block.instrs.iter().enumerate() {
        if defined_vreg(instr) != Some(index) {
            continue;
        }
        if found.is_some() {
            return None;
        }
        let start = match instr {
            MirInstr::Const {
                value: MirConst::Int(bits),
                ..
            } => StartValue::Constant(i64::from_ne_bytes(bits.to_ne_bytes())),
            MirInstr::Copy { source, .. } => StartValue::Register(*source),
            _ => return None,
        };
        found = Some((start, position));
    }
    found
}

pub fn index_map(basics: &[Basic]) -> Option<HashMap<MirVReg, u32>> {
    let mut map = HashMap::new();
    for (level, basic) in basics.iter().enumerate() {
        if map.contains_key(&basic.index) {
            return None;
        }
        map.insert(basic.index, u32::try_from(level).ok()?);
    }
    Some(map)
}

pub fn goto_target(function: &MirFunction, block: usize, target: usize) -> bool {
    matches!(
        function
            .blocks
            .get(block)
            .and_then(|item| item.terminator.as_ref()),
        Some(MirTerminator::Goto(next)) if next.index() == target
    )
}

pub fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    matches!(
        function.vregs.get(reg.index()).map(|info| &info.ty),
        Some(Ty::Int(IntKind::I64))
    )
}
