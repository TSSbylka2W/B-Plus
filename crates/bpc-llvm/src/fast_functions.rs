use bpc_hir::FunctionId;
use bpc_mir::{MirFunction, MirInstr, MirProgram, MirTerminator, MirVReg};
use std::collections::HashSet;

pub fn fast_functions(program: &MirProgram) -> HashSet<FunctionId> {
    let mut escaping = HashSet::new();
    for function in &program.functions {
        collect_escaping(function, &mut escaping);
    }
    program
        .functions
        .iter()
        .map(|function| function.id)
        .filter(|id| !escaping.contains(id))
        .collect()
}

fn collect_escaping(function: &MirFunction, escaping: &mut HashSet<FunctionId>) {
    let count = function.vregs.len();
    let mut defs = vec![0_u32; count];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = dest_of(instr)
                && let Some(slot) = defs.get_mut(dest.index())
            {
                *slot = slot.saturating_add(1);
            }
        }
    }
    let mut origin: Vec<Option<FunctionId>> = vec![None; count];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::FuncAddr { dest, function } = instr {
                if defs.get(dest.index()).copied() == Some(1) {
                    origin[dest.index()] = Some(*function);
                } else {
                    escaping.insert(*function);
                }
            }
        }
    }
    loop {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                let MirInstr::Copy { dest, source } = instr else {
                    continue;
                };
                if defs.get(dest.index()).copied() != Some(1) || origin[dest.index()].is_some() {
                    continue;
                }
                if let Some(id) = origin_of(*source, &origin) {
                    origin[dest.index()] = Some(id);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            scan_instr(instr, &origin, escaping);
        }
        match &block.terminator {
            Some(MirTerminator::Branch { condition, .. }) => {
                if let Some(id) = origin_of(*condition, &origin) {
                    escaping.insert(id);
                }
            }
            Some(MirTerminator::Return(Some(value))) => {
                if let Some(id) = origin_of(*value, &origin) {
                    escaping.insert(id);
                }
            }
            _ => {}
        }
    }
}

fn origin_of(reg: MirVReg, origin: &[Option<FunctionId>]) -> Option<FunctionId> {
    origin.get(reg.index()).copied().flatten()
}

fn scan_instr(instr: &MirInstr, origin: &[Option<FunctionId>], escaping: &mut HashSet<FunctionId>) {
    if let MirInstr::Copy { dest, source } = instr {
        if let Some(id) = origin_of(*source, origin)
            && origin_of(*dest, origin) != Some(id)
        {
            escaping.insert(id);
        }
        return;
    }
    let direct = match instr {
        MirInstr::Call { callee, .. } => Some(*callee),
        _ => None,
    };
    let mut uses = Vec::new();
    collect_uses(instr, &mut uses);
    for reg in uses {
        if Some(reg) == direct {
            continue;
        }
        if let Some(id) = origin_of(reg, origin) {
            escaping.insert(id);
        }
    }
}

fn dest_of(instr: &MirInstr) -> Option<MirVReg> {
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

fn collect_uses(instr: &MirInstr, out: &mut Vec<MirVReg>) {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
        MirInstr::Copy { source, .. }
        | MirInstr::Unary {
            operand: source, ..
        }
        | MirInstr::Cast {
            operand: source, ..
        }
        | MirInstr::VectorUnary {
            operand: source, ..
        } => out.push(*source),
        MirInstr::ScanEq { source, byte, .. } => {
            out.push(*source);
            out.push(*byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            out.push(*dest);
            out.push(*data);
            out.push(*table);
        }
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. }
        | MirInstr::BoundsCheck {
            index: left,
            length: right,
        } => {
            out.push(*left);
            out.push(*right);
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
        MirInstr::Offset { base, .. } => out.push(*base),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            out.push(*callee);
            out.extend(args.iter().copied());
            if let Some(sret) = sret {
                out.push(*sret);
            }
        }
        MirInstr::Index { base, index, .. } => {
            out.push(*base);
            out.push(*index);
        }
        MirInstr::Load { address, .. } | MirInstr::LoadBe { address, .. } => {
            out.push(*address);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            out.push(*address);
            out.push(*value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            out.push(*dest);
            out.push(*source);
        }
        MirInstr::Zero { address, .. } | MirInstr::Prefetch { address, .. } => out.push(*address),
    }
}
