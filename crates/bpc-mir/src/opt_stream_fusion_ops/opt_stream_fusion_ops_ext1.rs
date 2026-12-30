use super::{MirInstr, MirVReg};
pub fn rewrite_operands(instr: &mut MirInstr, from: MirVReg, to: MirVReg) {
    let swap = |reg: &mut MirVReg| {
        if *reg == from {
            *reg = to;
        }
    };
    match instr {
        MirInstr::Copy { source, .. } => swap(source),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            swap(left);
            swap(right);
        }
        MirInstr::VectorUnary { operand, .. }
        | MirInstr::Unary { operand, .. }
        | MirInstr::Cast { operand, .. } => swap(operand),
        MirInstr::ScanEq { source, byte, .. } => {
            swap(source);
            swap(byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            swap(dest);
            swap(data);
            swap(table);
        }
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
        MirInstr::Offset { base, .. } => swap(base),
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
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
    }
}
