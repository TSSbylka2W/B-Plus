use crate::emit_util::written_dest;
use bpc_mir::{MirConst, MirFunction, MirInstr};

pub fn single_def_consts(function: &MirFunction) -> Vec<Option<i64>> {
    let mut defs = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        if let Some(slot) = defs.get_mut(param.index()) {
            *slot = slot.saturating_add(1);
        }
    }
    if let Some(sret) = function.sret
        && let Some(slot) = defs.get_mut(sret.index())
    {
        *slot = slot.saturating_add(1);
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            let dest = match instr {
                MirInstr::Const { dest, .. } | MirInstr::Copy { dest, .. } => Some(*dest),
                _ => written_dest(instr),
            };
            if let Some(dest) = dest
                && let Some(slot) = defs.get_mut(dest.index())
            {
                *slot = slot.saturating_add(1);
            }
        }
    }
    let mut values = vec![None; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            let MirInstr::Const { dest, value } = instr else {
                continue;
            };
            if defs.get(dest.index()).copied() != Some(1) {
                continue;
            }
            let known = match value {
                MirConst::Int(number) => Some(number.cast_signed()),
                MirConst::Null => Some(0),
                _ => None,
            };
            if let Some(slot) = values.get_mut(dest.index()) {
                *slot = known;
            }
        }
    }
    values
}
