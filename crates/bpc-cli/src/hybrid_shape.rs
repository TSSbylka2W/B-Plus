use bpc_mir::{MirBlockId, MirFunction, MirInstr, MirTerminator, MirVReg};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub struct LoopShape {
    pub preheader: usize,
    pub body: usize,
    pub exit: usize,
    pub iv: MirVReg,
    pub limit: MirVReg,
    pub init_pos: usize,
}

pub fn i64_ty() -> Ty {
    Ty::Int(IntKind::I64)
}

fn dest_of(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::Select { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. } => Some(*dest),
        _ => None,
    }
}

fn entry_count(function: &MirFunction, target: usize) -> usize {
    let mut count = 0;
    for block in &function.blocks {
        match &block.terminator {
            Some(MirTerminator::Goto(next)) => {
                if next.index() == target {
                    count += 1;
                }
            }
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => {
                if then_block.index() == target {
                    count += 1;
                }
                if else_block.index() == target {
                    count += 1;
                }
            }
            _ => {}
        }
    }
    count
}

fn header_bounds(
    function: &MirFunction,
    header: usize,
) -> Option<(MirVReg, MirVReg, usize, usize)> {
    let block = function.blocks.get(header)?;
    let Some(MirTerminator::Branch {
        condition,
        then_block,
        else_block,
    }) = &block.terminator
    else {
        return None;
    };
    let (iv, limit) = block.instrs.iter().find_map(|instr| match instr {
        MirInstr::Binary {
            dest,
            op: BinaryOp::Less,
            left,
            right,
        } if dest == condition => Some((*left, *right)),
        _ => None,
    })?;
    Some((iv, limit, then_block.index(), else_block.index()))
}

fn inc_ok(function: &MirFunction, body: usize, inc: usize, header: usize) -> bool {
    function.blocks.get(inc).is_some_and(|block| {
        block.terminator == Some(MirTerminator::Goto(MirBlockId::new(header)))
            && function
                .blocks
                .get(body)
                .and_then(|item| item.terminator.as_ref())
                == Some(&MirTerminator::Goto(MirBlockId::new(inc)))
    })
}

fn init_position(
    function: &MirFunction,
    preheader: usize,
    iv: MirVReg,
    limit: MirVReg,
) -> Option<usize> {
    let block = function.blocks.get(preheader)?;
    let intrinsics = &block.instrs;
    let init_pos = intrinsics
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, instr)| (dest_of(instr) == Some(iv)).then_some(index))?;
    if !matches!(
        intrinsics.get(init_pos)?,
        MirInstr::Const { .. } | MirInstr::Copy { .. }
    ) {
        return None;
    }
    let limit_ready = function.params.contains(&limit)
        || intrinsics[..init_pos]
            .iter()
            .any(|instr| dest_of(instr) == Some(limit));
    limit_ready.then_some(init_pos)
}

pub fn loop_shape(
    function: &MirFunction,
    header: usize,
    nodes: &[usize],
    preheader: Option<usize>,
) -> Option<LoopShape> {
    if nodes.len() != 3 || !nodes.contains(&header) {
        return None;
    }
    let (iv, limit, body, exit) = header_bounds(function, header)?;
    if !nodes.contains(&body) || nodes.contains(&exit) || entry_count(function, exit) != 1 {
        return None;
    }
    let inc = *nodes
        .iter()
        .find(|index| **index != header && **index != body)?;
    if !inc_ok(function, body, inc, header) {
        return None;
    }
    let preheader = preheader?;
    if function.blocks.get(preheader)?.terminator
        != Some(MirTerminator::Goto(MirBlockId::new(header)))
    {
        return None;
    }
    let i64_type = i64_ty();
    if function.vregs.get(iv.index())?.ty != i64_type
        || function.vregs.get(limit.index())?.ty != i64_type
    {
        return None;
    }
    let init_pos = init_position(function, preheader, iv, limit)?;
    Some(LoopShape {
        preheader,
        body,
        exit,
        iv,
        limit,
        init_pos,
    })
}
