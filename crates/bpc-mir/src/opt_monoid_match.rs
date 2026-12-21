use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_stream_fusion_ops::ValueFacts;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub fn goto_target(function: &MirFunction, block: usize, target: usize) -> bool {
    matches!(
        function
            .blocks
            .get(block)
            .and_then(|block| block.terminator.as_ref()),
        Some(MirTerminator::Goto(next)) if next.index() == target
    )
}

pub fn header_compare(
    block: &crate::ir::MirBlock,
    condition: MirVReg,
) -> Option<(BinaryOp, MirVReg, MirVReg)> {
    let mut found = None;
    for instr in &block.instrs {
        match instr {
            MirInstr::Const { .. } => {}
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } if *dest == condition
                && matches!(op, BinaryOp::Less | BinaryOp::LessEqual)
                && found.is_none() =>
            {
                found = Some((*op, *left, *right));
            }
            _ => return None,
        }
    }
    found
}

pub struct EndDefinition(pub Option<usize>);

pub fn header_end_definition(
    block: &crate::ir::MirBlock,
    defs: &std::collections::HashMap<MirVReg, Vec<usize>>,
    end: MirVReg,
) -> Option<EndDefinition> {
    let Some(positions) = defs.get(&end) else {
        return Some(EndDefinition(None));
    };
    if positions.len() != 1 {
        return None;
    }
    let position = *positions.first()?;
    match block.instrs.get(position)? {
        MirInstr::Const { .. } | MirInstr::Copy { .. } => Some(EndDefinition(Some(position))),
        _ => None,
    }
}

pub fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    matches!(
        function.vregs.get(reg.index()).map(|info| &info.ty),
        Some(Ty::Int(IntKind::I64))
    )
}

pub fn is_increment_by_one(
    function: &MirFunction,
    block: &crate::ir::MirBlock,
    position: usize,
    reg: MirVReg,
    facts: &ValueFacts,
) -> bool {
    if !is_i64(function, reg) {
        return false;
    }
    let Some(MirInstr::Binary {
        dest,
        op: BinaryOp::Add,
        left,
        right,
    }) = block.instrs.get(position)
    else {
        return false;
    };
    if *dest != reg {
        return false;
    }
    let other = if *left == reg && *right != reg {
        *right
    } else if *right == reg && *left != reg {
        *left
    } else {
        return false;
    };
    facts.constant(other) == Some(1)
}

pub fn monoid_identity(op: BinaryOp) -> Option<u64> {
    match op {
        BinaryOp::Add | BinaryOp::BitOr | BinaryOp::BitXor => Some(0),
        BinaryOp::Multiply => Some(1),
        BinaryOp::BitAnd => Some(u64::MAX),
        _ => None,
    }
}
