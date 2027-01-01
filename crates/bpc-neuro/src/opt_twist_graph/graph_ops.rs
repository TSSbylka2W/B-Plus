use bpc_mir::{MirInstr, MirVReg};

pub(super) fn def_of(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::MulHigh { dest, .. }
        | MirInstr::VectorBinary { dest, .. }
        | MirInstr::VectorUnary { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::ScanEq { dest, .. }
        | MirInstr::ShuffleLut { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::MemCopy { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::Select { dest, .. }
        | MirInstr::VectorSimd { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => None,
    }
}

pub(super) fn uses_of(instr: &MirInstr, out: &mut Vec<MirVReg>) {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
        MirInstr::Copy { source, .. } => out.push(*source),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. } => {
            out.push(*left);
            out.push(*right);
        }
        MirInstr::VectorUnary { operand, .. }
        | MirInstr::Unary { operand, .. }
        | MirInstr::Cast { operand, .. } => out.push(*operand),
        MirInstr::ScanEq { source, byte, .. } => {
            out.push(*source);
            out.push(*byte);
        }
        MirInstr::ShuffleLut { data, table, .. } => {
            out.push(*data);
            out.push(*table);
        }
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            out.push(*callee);
            out.extend(args.iter().copied());
            if let Some(slot) = sret {
                out.push(*slot);
            }
        }
        MirInstr::Offset { base, .. } => out.push(*base),
        MirInstr::Index { base, index, .. } => {
            out.push(*base);
            out.push(*index);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Prefetch { address, .. }
        | MirInstr::Zero { address, .. } => out.push(*address),
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            out.push(*address);
            out.push(*value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            out.push(*dest);
            out.push(*source);
        }
        MirInstr::BoundsCheck { index, length } => {
            out.push(*index);
            out.push(*length);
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
    }
}

pub(super) fn is_vector(instr: &MirInstr) -> bool {
    matches!(
        instr,
        MirInstr::VectorBinary { .. }
            | MirInstr::VectorUnary { .. }
            | MirInstr::VectorCompare { .. }
            | MirInstr::ScanEq { .. }
            | MirInstr::ShuffleLut { .. }
            | MirInstr::VectorSimd { .. }
    )
}

pub(super) fn is_memory(instr: &MirInstr) -> bool {
    matches!(
        instr,
        MirInstr::Load { .. }
            | MirInstr::Store { .. }
            | MirInstr::LoadBe { .. }
            | MirInstr::StoreBe { .. }
            | MirInstr::MemCopy { .. }
            | MirInstr::Zero { .. }
            | MirInstr::BoundsCheck { .. }
            | MirInstr::Prefetch { .. }
    )
}
