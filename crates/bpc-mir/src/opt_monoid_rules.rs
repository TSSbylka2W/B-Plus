use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirFunction, MirInstr, MirTerminator};
use crate::opt_monoid_scan::Accumulator;
use std::collections::HashMap;

pub fn instruction_uses(instr: &MirInstr) -> Vec<MirVReg> {
    let mut uses = Vec::new();
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
        MirInstr::Copy { source, .. } => uses.push(*source),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            uses.push(*left);
            uses.push(*right);
        }
        MirInstr::Unary { operand, .. }
        | MirInstr::VectorUnary { operand, .. }
        | MirInstr::Cast { operand, .. } => uses.push(*operand),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            uses.push(*callee);
            uses.extend(args.iter().copied());
            if let Some(sret) = sret {
                uses.push(*sret);
            }
        }
        MirInstr::Offset { base, .. } => uses.push(*base),
        MirInstr::Index { base, index, .. } => {
            uses.push(*base);
            uses.push(*index);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => uses.push(*address),
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            uses.push(*address);
            uses.push(*value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            uses.push(*dest);
            uses.push(*source);
        }
        MirInstr::BoundsCheck { index, length } => {
            uses.push(*index);
            uses.push(*length);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            uses.push(*source);
            uses.push(*byte);
        }
        MirInstr::ShuffleLut { data, table, .. } => {
            uses.push(*data);
            uses.push(*table);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            uses.push(*condition);
            uses.push(*then_value);
            uses.push(*else_value);
        }
    }
    uses
}

pub fn terminator_uses(terminator: &MirTerminator) -> Vec<MirVReg> {
    match terminator {
        MirTerminator::Branch { condition, .. } => vec![*condition],
        MirTerminator::Return(Some(value)) => vec![*value],
        MirTerminator::Goto(_) | MirTerminator::Return(None) | MirTerminator::Unreachable => {
            Vec::new()
        }
    }
}

pub fn instruction_dest(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::MulHigh { dest, .. }
        | MirInstr::VectorBinary { dest, .. }
        | MirInstr::VectorSimd { dest, .. }
        | MirInstr::VectorUnary { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::ScanEq { dest, .. }
        | MirInstr::Select { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => None,
    }
}

pub fn supported_body_instr(instr: &MirInstr) -> bool {
    !matches!(
        instr,
        MirInstr::VectorBinary { .. }
            | MirInstr::VectorSimd { .. }
            | MirInstr::VectorUnary { .. }
            | MirInstr::VectorCompare { .. }
            | MirInstr::ScanEq { .. }
            | MirInstr::ShuffleLut { .. }
            | MirInstr::Opaque { .. }
            | MirInstr::ReadEvent { .. }
            | MirInstr::Prefetch { .. }
    )
}

pub fn defs_with_positions(block: &MirBlock) -> HashMap<MirVReg, Vec<usize>> {
    let mut defs: HashMap<MirVReg, Vec<usize>> = HashMap::new();
    for (position, instr) in block.instrs.iter().enumerate() {
        if let Some(dest) = instruction_dest(instr) {
            defs.entry(dest).or_default().push(position);
        }
    }
    defs
}

pub fn uses_at(block: &MirBlock, reg: MirVReg) -> Vec<usize> {
    let mut positions = Vec::new();
    for (position, instr) in block.instrs.iter().enumerate() {
        if instruction_uses(instr).contains(&reg) {
            positions.push(position);
        }
    }
    positions
}

pub fn reg_used_in_terminator(block: &MirBlock, reg: MirVReg) -> bool {
    block
        .terminator
        .as_ref()
        .is_some_and(|terminator| terminator_uses(terminator).contains(&reg))
}

pub fn reg_used_in_block_instrs(block: &MirBlock, reg: MirVReg) -> bool {
    block
        .instrs
        .iter()
        .any(|instr| instruction_uses(instr).contains(&reg))
}

pub fn reg_used_outside(function: &MirFunction, reg: MirVReg, header: usize, body: usize) -> bool {
    for (block_index, block) in function.blocks.iter().enumerate() {
        if block_index == header || block_index == body {
            continue;
        }
        if reg_used_in_block_instrs(block, reg) || reg_used_in_terminator(block, reg) {
            return true;
        }
    }
    false
}

pub fn body_dest_set(block: &MirBlock) -> HashMap<MirVReg, usize> {
    let mut counts = HashMap::new();
    for instr in &block.instrs {
        if let Some(dest) = instruction_dest(instr) {
            *counts.entry(dest).or_insert(0) += 1;
        }
    }
    counts
}

pub fn position_uses_all(block: &MirBlock, position: usize) -> HashMap<MirVReg, usize> {
    let mut counts = HashMap::new();
    if let Some(instr) = block.instrs.get(position) {
        for reg in instruction_uses(instr) {
            *counts.entry(reg).or_insert(0) += 1;
        }
    }
    counts
}

pub fn validate_temporaries(
    function: &MirFunction,
    (header, body): (usize, usize),
    (header_block, body_block): (&MirBlock, &MirBlock),
    defined: &HashMap<MirVReg, Vec<usize>>,
    index: MirVReg,
    inductions: &[MirVReg],
    accumulators: &[Accumulator],
) -> Option<()> {
    for &reg in defined.keys() {
        if reg == index
            || inductions.contains(&reg)
            || accumulators.iter().any(|item| item.reg == reg)
        {
            continue;
        }
        if reg_used_outside(function, reg, header, body) {
            return None;
        }
        if reg_used_in_block_instrs(header_block, reg) || reg_used_in_terminator(header_block, reg)
        {
            return None;
        }
        let first_def = defined.get(&reg)?.iter().copied().min()?;
        if uses_at(body_block, reg)
            .into_iter()
            .any(|position| position <= first_def)
        {
            return None;
        }
    }
    Some(())
}
