use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirVRegInfo};
pub fn fresh(function: &mut MirFunction, ty: bpc_typecheck::Ty) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty,
        unique: false,
        disjoint: false,
    });
    id
}

pub fn remap(
    instr: &MirInstr,
    map: &[(MirVReg, MirVReg)],
    old_index: MirVReg,
    new_index: MirVReg,
) -> Option<MirInstr> {
    let reg = |value: MirVReg| {
        if value == old_index {
            new_index
        } else {
            map.iter()
                .find(|(from, _)| *from == value)
                .map_or(value, |(_, to)| *to)
        }
    };
    Some(match instr {
        MirInstr::Const { dest, value } => MirInstr::Const {
            dest: reg(*dest),
            value: value.clone(),
        },
        MirInstr::Copy { dest, source } => MirInstr::Copy {
            dest: reg(*dest),
            source: reg(*source),
        },
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => MirInstr::Binary {
            dest: reg(*dest),
            op: *op,
            left: reg(*left),
            right: reg(*right),
        },
        MirInstr::Unary { dest, op, operand } => MirInstr::Unary {
            dest: reg(*dest),
            op: *op,
            operand: reg(*operand),
        },
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => MirInstr::Cast {
            dest: reg(*dest),
            operand: reg(*operand),
            target: target.clone(),
        },
        MirInstr::SlotAddr { dest, slot } => MirInstr::SlotAddr {
            dest: reg(*dest),
            slot: *slot,
        },
        MirInstr::Offset { dest, base, bytes } => MirInstr::Offset {
            dest: reg(*dest),
            base: reg(*base),
            bytes: *bytes,
        },
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => MirInstr::Index {
            dest: reg(*dest),
            base: reg(*base),
            index: reg(*index),
            scale: *scale,
        },
        MirInstr::Load { dest, address, ty } => MirInstr::Load {
            dest: reg(*dest),
            address: reg(*address),
            ty: ty.clone(),
        },
        MirInstr::Store { address, value, ty } => MirInstr::Store {
            address: reg(*address),
            value: reg(*value),
            ty: ty.clone(),
        },
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => MirInstr::Select {
            dest: reg(*dest),
            condition: reg(*condition),
            then_value: reg(*then_value),
            else_value: reg(*else_value),
        },
        _ => return None,
    })
}
