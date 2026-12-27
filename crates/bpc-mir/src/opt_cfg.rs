use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirTerminator};

pub fn remove_unreachable(function: &mut MirFunction) {
    let count = function.blocks.len();
    let mut reachable = vec![false; count];
    let mut stack = vec![function.entry];
    while let Some(id) = stack.pop() {
        let Some(slot) = reachable.get_mut(id.index()) else {
            continue;
        };
        if *slot {
            continue;
        }
        *slot = true;
        if let Some(terminator) = function
            .blocks
            .get(id.index())
            .and_then(|block| block.terminator.as_ref())
        {
            push_targets(terminator, &mut stack);
        }
    }
    if reachable.iter().all(|value| *value) {
        return;
    }
    let mut remap: Vec<Option<MirBlockId>> = vec![None; count];
    let mut next = 0_usize;
    for (index, is_reachable) in reachable.iter().enumerate() {
        if *is_reachable {
            remap[index] = Some(MirBlockId::new(next));
            next = next.saturating_add(1);
        }
    }
    let entry = function.entry;
    let old_blocks = std::mem::take(&mut function.blocks);
    let mut blocks = Vec::with_capacity(next);
    for (index, mut block) in old_blocks.into_iter().enumerate() {
        if !reachable.get(index).copied().unwrap_or(false) {
            continue;
        }
        remap_terminator(&mut block.terminator, &remap);
        blocks.push(block);
    }
    function.blocks = blocks;
    function.entry = remap
        .get(entry.index())
        .copied()
        .flatten()
        .unwrap_or_else(|| MirBlockId::new(0));
}

fn push_targets(terminator: &MirTerminator, stack: &mut Vec<MirBlockId>) {
    match terminator {
        MirTerminator::Goto(target) => stack.push(*target),
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            stack.push(*then_block);
            stack.push(*else_block);
        }
        MirTerminator::Return(_) | MirTerminator::Unreachable => {}
    }
}

fn remap_terminator(terminator: &mut Option<MirTerminator>, remap: &[Option<MirBlockId>]) {
    let Some(current) = terminator.as_mut() else {
        return;
    };
    let map = |id: MirBlockId| remap.get(id.index()).copied().flatten().unwrap_or(id);
    match current {
        MirTerminator::Goto(target) => *target = map(*target),
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            *then_block = map(*then_block);
            *else_block = map(*else_block);
        }
        MirTerminator::Return(_) | MirTerminator::Unreachable => {}
    }
}

pub fn eliminate_dead_code(function: &mut MirFunction) {
    loop {
        let mut used = vec![false; function.vregs.len()];
        for block in &function.blocks {
            if let Some(terminator) = &block.terminator {
                mark_terminator(terminator, &mut used);
            }
            for instr in &block.instrs {
                mark_uses(instr, &mut used);
            }
        }
        let mut changed = false;
        for block in &mut function.blocks {
            let before = block.instrs.len();
            block.instrs.retain(|instr| !is_dead(instr, &used));
            if block.instrs.len() != before {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

fn is_used(used: &[bool], reg: MirVReg) -> bool {
    used.get(reg.index()).copied().unwrap_or(true)
}

fn is_dead(instr: &MirInstr, used: &[bool]) -> bool {
    let pure_dest = match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::MulHigh { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Select { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::ScanEq { dest, .. } => Some(*dest),
        MirInstr::Opaque { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorSimd { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Call { .. }
        | MirInstr::Load { .. }
        | MirInstr::LoadBe { .. }
        | MirInstr::ReadEvent { .. }
        | MirInstr::Prefetch { .. } => None,
    };
    pure_dest.is_some_and(|dest| !is_used(used, dest))
}

fn mark_terminator(terminator: &MirTerminator, used: &mut [bool]) {
    match terminator {
        MirTerminator::Goto(_) | MirTerminator::Unreachable | MirTerminator::Return(None) => {}
        MirTerminator::Branch { condition, .. } => mark_use(*condition, used),
        MirTerminator::Return(Some(value)) => mark_use(*value, used),
    }
}

fn mark_use(reg: MirVReg, used: &mut [bool]) {
    if let Some(slot) = used.get_mut(reg.index()) {
        *slot = true;
    }
}

fn mark_uses(instr: &MirInstr, used: &mut [bool]) {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
        MirInstr::Copy { source, .. } => {
            mark_use(*source, used);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            mark_use(*dest, used);
            mark_use(*source, used);
        }
        MirInstr::VectorBinary {
            dest, left, right, ..
        }
        | MirInstr::VectorSimd {
            dest, left, right, ..
        } => {
            mark_use(*dest, used);
            mark_use(*left, used);
            mark_use(*right, used);
        }
        MirInstr::VectorUnary { dest, operand, .. } => {
            mark_use(*dest, used);
            mark_use(*operand, used);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            mark_use(*source, used);
            mark_use(*byte, used);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            mark_use(*dest, used);
            mark_use(*data, used);
            mark_use(*table, used);
        }
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            mark_use(*left, used);
            mark_use(*right, used);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => {
            mark_use(*operand, used);
        }
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            mark_use(*callee, used);
            for arg in args {
                mark_use(*arg, used);
            }
            if let Some(sret) = sret {
                mark_use(*sret, used);
            }
        }
        MirInstr::Offset { base, .. } => mark_use(*base, used),
        MirInstr::Index { base, index, .. } => {
            mark_use(*base, used);
            mark_use(*index, used);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => {
            mark_use(*address, used);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            mark_use(*address, used);
            mark_use(*value, used);
        }
        MirInstr::BoundsCheck { index, length } => {
            mark_use(*index, used);
            mark_use(*length, used);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            mark_use(*condition, used);
            mark_use(*then_value, used);
            mark_use(*else_value, used);
        }
    }
}
