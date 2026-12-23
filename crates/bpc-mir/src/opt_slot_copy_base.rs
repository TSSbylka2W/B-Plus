use crate::ids::MirVReg;
use crate::ir::MirInstr;
use crate::opt_slot_analysis::{Base, BaseDef};
use std::collections::HashMap;

pub enum WriteTarget {
    Unknown,
    Base(Base),
}

pub fn write_base(instr: &MirInstr, base_defs: &HashMap<MirVReg, BaseDef>) -> Option<WriteTarget> {
    match instr {
        MirInstr::MemCopy { dest, .. }
        | MirInstr::VectorBinary { dest, .. }
        | MirInstr::VectorSimd { dest, .. }
        | MirInstr::VectorUnary { dest, .. } => Some(base_target(*dest, base_defs)),
        MirInstr::Zero { address, .. }
        | MirInstr::Store { address, .. }
        | MirInstr::StoreBe { address, .. } => Some(base_target(*address, base_defs)),
        MirInstr::Call { .. } | MirInstr::Opaque { .. } | MirInstr::ReadEvent { .. } => {
            Some(WriteTarget::Unknown)
        }
        _ => None,
    }
}

fn base_target(reg: MirVReg, defs: &HashMap<MirVReg, BaseDef>) -> WriteTarget {
    base_of(reg, defs).map_or(WriteTarget::Unknown, WriteTarget::Base)
}

pub fn base_of(reg: MirVReg, defs: &HashMap<MirVReg, BaseDef>) -> Option<Base> {
    let mut current = reg;
    for _ in 0..32 {
        match defs.get(&current).copied()? {
            BaseDef::Slot(slot) => return Some(Base::Slot(slot)),
            BaseDef::Global(global) => return Some(Base::Global(global)),
            BaseDef::Derived(base) => current = base,
            BaseDef::Unknown => return None,
        }
    }
    None
}
