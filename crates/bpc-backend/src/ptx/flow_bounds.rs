use crate::ptx::flow::State;
use crate::ptx::ranges::Range;
use crate::ptx::flow_guard::{clamps_for, loop_bound};
use bpc_mir::{MirConst, MirFunction, MirInstr, MirTerminator, MirVReg};
use bpc_parser::ast::BinaryOp;
use std::collections::BTreeSet;

pub(crate) struct Step {
    pub vreg: MirVReg,
    pub delta: i64,
}

pub(crate) fn loop_plan(
    function: &MirFunction,
    component: &[usize],
    entry: &State,
) -> Result<(Vec<(MirVReg, Range)>, i64), String> {
    let members: BTreeSet<usize> = component.iter().copied().collect();
    let modified = modified_vregs(function, &members);
    let steps = modified
        .iter()
        .filter_map(|vreg| constant_step(function, &members, *vreg).map(|delta| Step { vreg: *vreg, delta }))
        .collect::<Vec<_>>();
    let bound = loop_bound(function, component, &members, entry, &steps)?;
    let clamps = clamps_for(entry, &steps, bound);
    Ok((clamps, bound))
}

fn modified_vregs(function: &MirFunction, members: &BTreeSet<usize>) -> BTreeSet<MirVReg> {
    let mut dests = BTreeSet::new();
    let mut uses = BTreeSet::new();
    for block_index in members {
        let Some(block) = function.blocks.get(*block_index) else {
            continue;
        };
        for instr in &block.instrs {
            collect_io(instr, &mut dests, &mut uses);
        }
        if let Some(MirTerminator::Branch { condition, .. }) = &block.terminator {
            uses.insert(*condition);
        }
    }
    dests.intersection(&uses).copied().collect()
}

fn collect_io(instr: &MirInstr, dests: &mut BTreeSet<MirVReg>, uses: &mut BTreeSet<MirVReg>) {
    match instr {
        MirInstr::Const { dest, .. } | MirInstr::Load { dest, .. } => {
            dests.insert(*dest);
        }
        MirInstr::Copy { dest, source } => {
            dests.insert(*dest);
            uses.insert(*source);
        }
        MirInstr::Binary { dest, left, right, .. } => {
            dests.insert(*dest);
            uses.extend([*left, *right]);
        }
        MirInstr::Unary { dest, operand, .. } | MirInstr::Cast { dest, operand, .. } => {
            dests.insert(*dest);
            uses.insert(*operand);
        }
        MirInstr::Select { dest, condition, then_value, else_value } => {
            dests.insert(*dest);
            uses.extend([*condition, *then_value, *else_value]);
        }
        MirInstr::Index { dest, base, index, .. } => {
            dests.insert(*dest);
            uses.extend([*base, *index]);
        }
        MirInstr::SlotAddr { dest, .. } => {
            dests.insert(*dest);
        }
        MirInstr::Offset { dest, .. } => {
            dests.insert(*dest);
            if let MirInstr::Offset { base, .. } = instr {
                uses.insert(*base);
            }
        }
        MirInstr::Store { address, value, .. } => {
            uses.extend([*address, *value]);
        }
        MirInstr::Prefetch { address, .. } | MirInstr::Zero { address, .. } => {
            uses.insert(*address);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            uses.extend([*dest, *source]);
        }
        MirInstr::BoundsCheck { index, length } => {
            uses.extend([*index, *length]);
        }
        MirInstr::VectorBinary { left, right, .. } | MirInstr::VectorCompare { left, right, .. } => {
            uses.extend([*left, *right]);
        }
        MirInstr::VectorUnary { operand, .. } => {
            uses.insert(*operand);
        }
        _ => {}
    }
}

pub(crate) fn const_value(function: &MirFunction, vreg: MirVReg) -> Option<i64> {
    function.blocks.iter().find_map(|block| {
        block.instrs.iter().find_map(|instr| match instr {
            MirInstr::Const { dest, value: MirConst::Int(bits) } if *dest == vreg => Some(*bits as i64),
            _ => None,
        })
    })
}

fn constant_step(function: &MirFunction, members: &BTreeSet<usize>, vreg: MirVReg) -> Option<i64> {
    let mut found: Option<i64> = None;
    for block_index in members {
        let block = function.blocks.get(*block_index)?;
        for instr in &block.instrs {
            let step = match instr {
                MirInstr::Binary { dest, op: BinaryOp::Add, left, right }
                    if *dest == vreg && (*left == vreg || *right == vreg) =>
                {
                    let other = if *left == vreg { *right } else { *left };
                    const_value(function, other)
                }
                MirInstr::Binary { dest, op: BinaryOp::Subtract, left, right }
                    if *dest == vreg && *left == vreg =>
                {
                    const_value(function, *right).map(|value| -value)
                }
                MirInstr::Copy { dest, source } if *dest == vreg => copy_step(function, members, vreg, *source),
                _ => None,
            };
            if let Some(delta) = step {
                if let Some(previous) = found && previous != delta {
                    return None;
                }
                found = Some(delta);
            }
        }
    }
    found
}

fn copy_step(function: &MirFunction, members: &BTreeSet<usize>, vreg: MirVReg, source: MirVReg) -> Option<i64> {
    for block_index in members {
        let block = function.blocks.get(*block_index)?;
        for instr in &block.instrs {
            match instr {
                MirInstr::Binary { dest, op: BinaryOp::Add, left, right }
                    if *dest == source && *left == vreg => return const_value(function, *right),
                MirInstr::Binary { dest, op: BinaryOp::Add, left, right }
                    if *dest == source && *right == vreg => return const_value(function, *left),
                MirInstr::Binary { dest, op: BinaryOp::Subtract, left, right }
                    if *dest == source && *left == vreg => return const_value(function, *right).map(|v| -v),
                _ => {}
            }
        }
    }
    None
}
