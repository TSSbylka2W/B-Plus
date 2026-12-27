use crate::regalloc_scan::Scan;
use bpc_mir::{MirFunction, MirInstr, MirTerminator, MirVReg};

pub fn extend_loops(function: &MirFunction, scan: &mut Scan) {
    let count = scan.starts.len();
    let blocks = function.blocks.len();
    if count == 0 || blocks == 0 {
        return;
    }
    let (uses, defs) = block_sets(function, count);
    let live_in = live_in_sets(function, &uses, &defs, count);
    for (source, block) in function.blocks.iter().enumerate() {
        let Some(terminator) = &block.terminator else {
            continue;
        };
        let Some(end) = scan.block_end.get(source).copied() else {
            continue;
        };
        for target in successors(terminator) {
            if target > source {
                continue;
            }
            let Some(header) = live_in.get(target) else {
                continue;
            };
            let Some(start) = scan.block_start.get(target).copied() else {
                continue;
            };
            for (reg, live) in header.iter().enumerate() {
                if *live {
                    extend_start(scan, reg, start);
                    extend_end(scan, reg, end);
                }
            }
        }
    }
}

fn extend_start(scan: &mut Scan, reg: usize, start: usize) {
    if scan.used.get(reg).copied() != Some(true) {
        return;
    }
    let Some(current) = scan.starts.get_mut(reg) else {
        return;
    };
    if *current != usize::MAX && start < *current {
        *current = start;
    }
}

fn extend_end(scan: &mut Scan, reg: usize, end: usize) {
    if scan.used.get(reg).copied() != Some(true) {
        return;
    }
    let Some(current) = scan.ends.get_mut(reg) else {
        return;
    };
    if *current != usize::MAX && *current < end {
        *current = end;
    }
}

fn successors(terminator: &MirTerminator) -> Vec<usize> {
    match terminator {
        MirTerminator::Goto(target) => vec![target.index()],
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => vec![then_block.index(), else_block.index()],
        _ => Vec::new(),
    }
}

fn block_sets(function: &MirFunction, count: usize) -> (Vec<Vec<bool>>, Vec<Vec<bool>>) {
    let mut uses = vec![vec![false; count]; function.blocks.len()];
    let mut defs = vec![vec![false; count]; function.blocks.len()];
    for (index, block) in function.blocks.iter().enumerate() {
        let (Some(use_set), Some(def_set)) = (uses.get_mut(index), defs.get_mut(index)) else {
            continue;
        };
        for instr in &block.instrs {
            record_instr(instr, use_set, def_set);
        }
        if let Some(terminator) = &block.terminator {
            record_terminator(terminator, use_set, def_set);
        }
    }
    (uses, defs)
}

fn mark_use(reg: MirVReg, uses: &mut [bool], defs: &[bool]) {
    let index = reg.index();
    if defs.get(index).copied() == Some(true) {
        return;
    }
    if let Some(slot) = uses.get_mut(index) {
        *slot = true;
    }
}

fn mark_def(reg: MirVReg, defs: &mut [bool]) {
    if let Some(slot) = defs.get_mut(reg.index()) {
        *slot = true;
    }
}

fn record_instr(instr: &MirInstr, uses: &mut [bool], defs: &mut [bool]) {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
        MirInstr::Copy { source, .. } => mark_use(*source, uses, defs),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            mark_use(*left, uses, defs);
            mark_use(*right, uses, defs);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => {
            mark_use(*operand, uses, defs);
        }
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            mark_use(*callee, uses, defs);
            for arg in args {
                mark_use(*arg, uses, defs);
            }
            if let Some(value) = sret {
                mark_use(*value, uses, defs);
            }
        }
        MirInstr::Offset { base, .. } => mark_use(*base, uses, defs),
        MirInstr::Index { base, index, .. } => {
            mark_use(*base, uses, defs);
            mark_use(*index, uses, defs);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => {
            mark_use(*address, uses, defs);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            mark_use(*address, uses, defs);
            mark_use(*value, uses, defs);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            mark_use(*dest, uses, defs);
            mark_use(*source, uses, defs);
        }
        MirInstr::VectorBinary {
            dest, left, right, ..
        }
        | MirInstr::VectorSimd {
            dest, left, right, ..
        } => {
            mark_use(*dest, uses, defs);
            mark_use(*left, uses, defs);
            mark_use(*right, uses, defs);
        }
        MirInstr::VectorUnary { dest, operand, .. } => {
            mark_use(*dest, uses, defs);
            mark_use(*operand, uses, defs);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            mark_use(*source, uses, defs);
            mark_use(*byte, uses, defs);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            mark_use(*dest, uses, defs);
            mark_use(*data, uses, defs);
            mark_use(*table, uses, defs);
        }
        MirInstr::BoundsCheck { index, length } => {
            mark_use(*index, uses, defs);
            mark_use(*length, uses, defs);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            mark_use(*condition, uses, defs);
            mark_use(*then_value, uses, defs);
            mark_use(*else_value, uses, defs);
        }
    }
    if let Some(dest) = destination(instr) {
        mark_def(dest, defs);
    }
}

fn destination(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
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
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::ScanEq { dest, .. }
        | MirInstr::Select { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        _ => None,
    }
}

fn record_terminator(terminator: &MirTerminator, uses: &mut [bool], defs: &[bool]) {
    match terminator {
        MirTerminator::Branch { condition, .. } => mark_use(*condition, uses, defs),
        MirTerminator::Return(Some(value)) => mark_use(*value, uses, defs),
        _ => {}
    }
}

fn live_in_sets(
    function: &MirFunction,
    uses: &[Vec<bool>],
    defs: &[Vec<bool>],
    count: usize,
) -> Vec<Vec<bool>> {
    let blocks = function.blocks.len();
    let mut live_in = vec![vec![false; count]; blocks];
    let successors: Vec<Vec<usize>> = function
        .blocks
        .iter()
        .map(|block| block.terminator.as_ref().map_or_else(Vec::new, successors))
        .collect();
    loop {
        let mut changed = false;
        for block in (0..blocks).rev() {
            let mut live_out = vec![false; count];
            for &target in &successors[block] {
                if let Some(target_in) = live_in.get(target) {
                    for (slot, value) in live_out.iter_mut().zip(target_in) {
                        *slot |= *value;
                    }
                }
            }
            let Some(use_set) = uses.get(block) else {
                continue;
            };
            let Some(def_set) = defs.get(block) else {
                continue;
            };
            let mut input = use_set.clone();
            for reg in 0..count {
                if live_out[reg] && !def_set[reg] {
                    input[reg] = true;
                }
            }
            if live_in.get(block) != Some(&input) {
                live_in[block] = input;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    live_in
}
