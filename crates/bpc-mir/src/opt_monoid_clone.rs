use crate::ids::MirVReg;
use crate::ir::MirInstr;
use crate::opt_stream_fusion_ops::rewrite_operands;
use std::collections::HashMap;

fn map_dest(instr: &mut MirInstr, map: &HashMap<MirVReg, MirVReg>) {
    let dest = match instr {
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
        | MirInstr::Select { dest, .. } => Some(dest),
        MirInstr::Call { dest, .. } => dest.as_mut(),
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => None,
    };
    if let Some(dest) = dest
        && let Some(replacement) = map.get(dest).copied()
    {
        *dest = replacement;
    }
}

pub fn clone_instruction(instr: &MirInstr, map: &[(MirVReg, MirVReg)]) -> MirInstr {
    let mut cloned = instr.clone();
    for &(from, to) in map {
        if from != to {
            rewrite_operands(&mut cloned, from, to);
        }
    }
    let lookup: HashMap<MirVReg, MirVReg> = map.iter().copied().collect();
    map_dest(&mut cloned, &lookup);
    cloned
}
