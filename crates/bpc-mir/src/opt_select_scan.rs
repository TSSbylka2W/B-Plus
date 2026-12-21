use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use std::collections::{HashMap, HashSet};

pub fn written_dest(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Select { dest, .. } => Some(*dest),
        _ => None,
    }
}

fn any_written_dest(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::VectorBinary { dest, .. }
        | MirInstr::VectorUnary { dest, .. }
        | MirInstr::VectorCompare { dest, .. } => Some(*dest),
        _ => written_dest(instr),
    }
}

pub fn speculatable(instr: &MirInstr, consts: &HashMap<MirVReg, u64>) -> bool {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::Copy { .. }
        | MirInstr::Cast { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Index { .. }
        | MirInstr::Select { .. } => true,
        MirInstr::Unary { op, .. } => !matches!(op, UnaryOp::Dereference),
        MirInstr::Binary { op, right, .. } => match op {
            BinaryOp::Divide | BinaryOp::Remainder => consts
                .get(right)
                .is_some_and(|value| *value != 0 && *value != u64::MAX),
            _ => true,
        },
        _ => false,
    }
}

pub fn collect_reads(instr: &MirInstr, out: &mut Vec<MirVReg>) {
    match instr {
        MirInstr::Copy { source, .. } => out.push(*source),
        MirInstr::Binary { left, right, .. } => {
            out.push(*left);
            out.push(*right);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => out.push(*operand),
        MirInstr::Offset { base, .. } => out.push(*base),
        MirInstr::Index { base, index, .. } => {
            out.push(*base);
            out.push(*index);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            out.push(*condition);
            out.push(*then_value);
            out.push(*else_value);
        }
        _ => {}
    }
}

pub fn single_def_consts(function: &MirFunction) -> HashMap<MirVReg, u64> {
    let mut defs: HashMap<MirVReg, usize> = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = any_written_dest(instr) {
                *defs.entry(dest).or_insert(0) += 1;
            }
        }
    }
    let mut consts = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Const {
                dest,
                value: MirConst::Int(value),
            } = instr
                && defs.get(dest).copied().unwrap_or(0) == 1
            {
                consts.insert(*dest, *value);
            }
        }
    }
    consts
}

pub fn outside_mentions(
    function: &MirFunction,
    forbidden: &[usize],
    then_blocks: &[usize],
    else_blocks: &[usize],
    written: &HashSet<MirVReg>,
) -> bool {
    if written.is_empty() {
        return false;
    }
    for (index, block) in function.blocks.iter().enumerate() {
        if forbidden.contains(&index)
            || then_blocks.contains(&index)
            || else_blocks.contains(&index)
        {
            continue;
        }
        let mut mentions = HashSet::new();
        for instr in &block.instrs {
            collect_all_mentions(instr, &mut mentions);
        }
        if let Some(terminator) = &block.terminator {
            collect_terminator_mentions(terminator, &mut mentions);
        }
        if mentions.iter().any(|reg| written.contains(reg)) {
            return true;
        }
    }
    false
}

fn collect_all_mentions(instr: &MirInstr, out: &mut HashSet<MirVReg>) {
    if let Some(dest) = any_written_dest(instr) {
        out.insert(dest);
    }
    match instr {
        MirInstr::Copy { source, .. } => {
            out.insert(*source);
        }
        MirInstr::Binary { left, right, .. } | MirInstr::VectorCompare { left, right, .. } => {
            out.insert(*left);
            out.insert(*right);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => {
            out.insert(*operand);
        }
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            out.insert(*callee);
            out.extend(args.iter().copied());
            if let Some(sret) = sret {
                out.insert(*sret);
            }
        }
        MirInstr::Offset { base, .. } => {
            out.insert(*base);
        }
        MirInstr::Index { base, index, .. } => {
            out.insert(*base);
            out.insert(*index);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. } => {
            out.insert(*address);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            out.insert(*address);
            out.insert(*value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            out.insert(*dest);
            out.insert(*source);
        }
        MirInstr::VectorBinary {
            dest, left, right, ..
        } => {
            out.insert(*dest);
            out.insert(*left);
            out.insert(*right);
        }
        MirInstr::VectorUnary { dest, operand, .. } => {
            out.insert(*dest);
            out.insert(*operand);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            out.insert(*source);
            out.insert(*byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            out.insert(*dest);
            out.insert(*data);
            out.insert(*table);
        }
        MirInstr::BoundsCheck { index, length } => {
            out.insert(*index);
            out.insert(*length);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            out.insert(*condition);
            out.insert(*then_value);
            out.insert(*else_value);
        }
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
    }
}

fn collect_terminator_mentions(terminator: &MirTerminator, out: &mut HashSet<MirVReg>) {
    match terminator {
        MirTerminator::Branch { condition, .. } => {
            out.insert(*condition);
        }
        MirTerminator::Return(Some(value)) => {
            out.insert(*value);
        }
        MirTerminator::Goto(_) | MirTerminator::Return(None) | MirTerminator::Unreachable => {}
    }
}

pub fn predecessor_counts(function: &MirFunction) -> Vec<usize> {
    let mut counts = vec![0_usize; function.blocks.len()];
    for block in &function.blocks {
        let Some(terminator) = &block.terminator else {
            continue;
        };
        match terminator {
            MirTerminator::Goto(target) => {
                if let Some(slot) = counts.get_mut(target.index()) {
                    *slot = slot.saturating_add(1);
                }
            }
            MirTerminator::Branch {
                then_block,
                else_block,
                ..
            } => {
                for target in [*then_block, *else_block] {
                    if let Some(slot) = counts.get_mut(target.index()) {
                        *slot = slot.saturating_add(1);
                    }
                }
            }
            MirTerminator::Return(_) | MirTerminator::Unreachable => {}
        }
    }
    counts
}
