use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};

pub fn may_write_memory(instr: &MirInstr) -> bool {
    matches!(
        instr,
        MirInstr::Store { .. }
            | MirInstr::StoreBe { .. }
            | MirInstr::MemCopy { .. }
            | MirInstr::Zero { .. }
            | MirInstr::Call { .. }
            | MirInstr::Opaque { .. }
    )
}

pub fn replace_instr_uses(instr: &mut MirInstr, from: MirVReg, to: MirVReg) {
    let swap = |reg: &mut MirVReg| {
        if *reg == from {
            *reg = to;
        }
    };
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
        } => swap(source),
        MirInstr::VectorUnary { operand, .. } => swap(operand),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. } => {
            swap(left);
            swap(right);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            swap(source);
            swap(byte);
        }
        MirInstr::ShuffleLut { data, table, .. } => {
            swap(data);
            swap(table);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            swap(condition);
            swap(then_value);
            swap(else_value);
        }
        MirInstr::Offset { base, .. } => swap(base),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            swap(callee);
            for arg in args {
                swap(arg);
            }
            if let Some(sret) = sret {
                swap(sret);
            }
        }
        MirInstr::Index { base, index, .. } => {
            swap(base);
            swap(index);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => swap(address),
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            swap(address);
            swap(value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            swap(dest);
            swap(source);
        }
        MirInstr::BoundsCheck { index, length } => {
            swap(index);
            swap(length);
        }
    }
}

pub fn replace_term_uses(terminator: &mut MirTerminator, from: MirVReg, to: MirVReg) {
    match terminator {
        MirTerminator::Branch { condition, .. } => {
            if *condition == from {
                *condition = to;
            }
        }
        MirTerminator::Return(Some(value)) if *value == from => *value = to,
        MirTerminator::Goto(_) | MirTerminator::Return(_) | MirTerminator::Unreachable => {}
    }
}

pub fn predecessors(function: &MirFunction) -> Vec<Vec<usize>> {
    let mut preds = vec![Vec::new(); function.blocks.len()];
    for (source, block) in function.blocks.iter().enumerate() {
        match block.terminator.as_ref() {
            Some(MirTerminator::Goto(target)) => {
                if let Some(list) = preds.get_mut(target.index()) {
                    list.push(source);
                }
            }
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => {
                for target in [then_block.index(), else_block.index()] {
                    if let Some(list) = preds.get_mut(target) {
                        list.push(source);
                    }
                }
            }
            Some(MirTerminator::Return(_) | MirTerminator::Unreachable) | None => {}
        }
    }
    preds
}
