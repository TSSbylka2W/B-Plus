use crate::error::BackendError;
use bpc_mir::{MirBlockId, MirInstr, MirVReg};
use bpc_typecheck::Ty;

pub fn is_unsigned(ty: &Ty) -> bool {
    matches!(ty, Ty::Int(kind) if !kind.is_signed())
}

pub fn block_label(labels: &[usize], id: MirBlockId) -> Result<usize, BackendError> {
    labels
        .get(id.index())
        .copied()
        .ok_or_else(|| BackendError::new(format!("missing MIR block {}", id.index())))
}

pub fn written_dest(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::MulHigh { dest, .. }
        | MirInstr::Select { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::ScanEq { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        _ => None,
    }
}

pub fn align_up(value: usize, align: usize) -> Option<usize> {
    if align <= 1 {
        return Some(value);
    }
    let mask = align - 1;
    value.checked_add(mask).map(|sum| sum & !mask)
}
