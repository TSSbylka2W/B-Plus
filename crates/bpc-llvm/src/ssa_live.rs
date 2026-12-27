use crate::ssa::ssa_dest;
use bpc_mir::{MirFunction, MirInstr, MirTerminator, MirVReg};

pub fn live_in(function: &MirFunction) -> Vec<Vec<bool>> {
    let vars = function.vregs.len();
    let blocks = function.blocks.len();
    let mut used = vec![vec![false; vars]; blocks];
    let mut defined = vec![vec![false; vars]; blocks];
    for (index, block) in function.blocks.iter().enumerate() {
        let mut local = vec![false; vars];
        for instr in &block.instrs {
            for reg in instr_uses(instr) {
                let var = reg.index();
                if var < vars && !local[var] {
                    used[index][var] = true;
                }
            }
            if let Some(var) = ssa_dest(instr)
                && var < vars
            {
                defined[index][var] = true;
                local[var] = true;
            }
        }
        for reg in terminator_uses(block.terminator.as_ref()) {
            let var = reg.index();
            if var < vars && !local[var] {
                used[index][var] = true;
            }
        }
    }
    let succs = successors(function);
    let mut live = vec![vec![false; vars]; blocks];
    loop {
        let mut changed = false;
        for block in 0..blocks {
            let mut out = vec![false; vars];
            for &succ in &succs[block] {
                if let Some(row) = live.get(succ) {
                    for (slot, value) in out.iter_mut().zip(row) {
                        *slot |= *value;
                    }
                }
            }
            for var in 0..vars {
                let value = used[block][var] || (out[var] && !defined[block][var]);
                if value && !live[block][var] {
                    live[block][var] = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    live
}

fn successors(function: &MirFunction) -> Vec<Vec<usize>> {
    let blocks = function.blocks.len();
    let mut result = vec![Vec::new(); blocks];
    for (index, block) in function.blocks.iter().enumerate() {
        match block.terminator.as_ref() {
            Some(MirTerminator::Goto(target)) => result[index].push(target.index()),
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => result[index].extend([then_block.index(), else_block.index()]),
            _ => {}
        }
    }
    result
}

fn terminator_uses(terminator: Option<&MirTerminator>) -> Vec<MirVReg> {
    match terminator {
        Some(MirTerminator::Branch { condition, .. }) => vec![*condition],
        Some(MirTerminator::Return(Some(value))) => vec![*value],
        _ => Vec::new(),
    }
}

fn instr_uses(instr: &MirInstr) -> Vec<MirVReg> {
    let mut uses = Vec::new();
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
        } => uses.push(*source),
        MirInstr::VectorUnary { dest, operand, .. } => {
            uses.push(*dest);
            uses.push(*operand);
        }
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            uses.push(*left);
            uses.push(*right);
        }
        MirInstr::VectorBinary {
            dest, left, right, ..
        }
        | MirInstr::VectorSimd {
            dest, left, right, ..
        } => {
            uses.push(*dest);
            uses.push(*left);
            uses.push(*right);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            uses.push(*source);
            uses.push(*byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            uses.push(*dest);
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
        MirInstr::Offset { base, .. } => uses.push(*base),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            uses.push(*callee);
            uses.extend(args.iter().copied());
            if let Some(sret) = sret {
                uses.push(*sret);
            }
        }
        MirInstr::Index { base, index, .. } => {
            uses.push(*base);
            uses.push(*index);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => {
            uses.push(*address);
        }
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
    }
    uses
}
