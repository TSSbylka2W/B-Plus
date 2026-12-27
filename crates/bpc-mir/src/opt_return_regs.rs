use crate::ids::MirVReg;
use crate::ir::MirInstr;

pub fn instruction_value_regs(instr: &MirInstr) -> Vec<MirVReg> {
    match instr {
        MirInstr::Store { value, .. } | MirInstr::StoreBe { value, .. } => vec![*value],
        MirInstr::MemCopy { source, .. } => vec![*source],
        _ => Vec::new(),
    }
}

pub fn all_regs(instr: &MirInstr) -> Vec<MirVReg> {
    let mut regs = Vec::new();
    match instr {
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => regs.extend([*left, *right]),
        MirInstr::Unary { operand, .. }
        | MirInstr::Cast { operand, .. }
        | MirInstr::VectorUnary { operand, .. } => regs.push(*operand),
        MirInstr::Offset { base, .. } => regs.push(*base),
        MirInstr::Index { base, index, .. } => regs.extend([*base, *index]),
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            regs.extend([*address, *value]);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => regs.push(*address),
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => regs.extend([*condition, *then_value, *else_value]),
        MirInstr::MemCopy { dest, source, .. } => regs.extend([*dest, *source]),
        MirInstr::BoundsCheck { index, length } => regs.extend([*index, *length]),
        MirInstr::ScanEq { source, byte, .. } => regs.extend([*source, *byte]),
        MirInstr::ShuffleLut { data, table, .. } => regs.extend([*data, *table]),
        MirInstr::Call { args, .. } => regs.extend(args.iter().copied()),
        MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. }
        | MirInstr::Const { .. }
        | MirInstr::Copy { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. } => {}
    }
    regs
}
