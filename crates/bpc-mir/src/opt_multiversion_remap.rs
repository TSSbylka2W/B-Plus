use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirVRegInfo};
use bpc_typecheck::Ty;

pub fn fresh(function: &mut MirFunction, ty: Ty) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty,
        unique: false,
        disjoint: false,
    });
    id
}

fn map_reg(
    value: MirVReg,
    map: &[(MirVReg, MirVReg)],
    old_index: MirVReg,
    new_index: MirVReg,
) -> MirVReg {
    if value == old_index {
        return new_index;
    }
    map.iter()
        .find(|(from, _)| *from == value)
        .map_or(value, |(_, to)| *to)
}

pub fn remap(
    instr: &MirInstr,
    map: &[(MirVReg, MirVReg)],
    old_index: MirVReg,
    new_index: MirVReg,
) -> Option<MirInstr> {
    let reg = |value: MirVReg| map_reg(value, map, old_index, new_index);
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
        MirInstr::MulHigh { dest, left, right } => MirInstr::MulHigh {
            dest: reg(*dest),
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
        _ => return remap_extra(instr, &reg),
    })
}

fn remap_extra(instr: &MirInstr, reg: &impl Fn(MirVReg) -> MirVReg) -> Option<MirInstr> {
    Some(match instr {
        MirInstr::FuncAddr { dest, function } => MirInstr::FuncAddr {
            dest: reg(*dest),
            function: *function,
        },
        MirInstr::Call {
            dest,
            callee,
            args,
            sret,
        } => MirInstr::Call {
            dest: dest.map(reg),
            callee: reg(*callee),
            args: args.iter().map(|arg| reg(*arg)).collect(),
            sret: sret.map(reg),
        },
        MirInstr::GlobalAddr { dest, global } => MirInstr::GlobalAddr {
            dest: reg(*dest),
            global: *global,
        },
        MirInstr::LoadBe {
            dest,
            address,
            kind,
        } => MirInstr::LoadBe {
            dest: reg(*dest),
            address: reg(*address),
            kind: *kind,
        },
        MirInstr::StoreBe {
            address,
            value,
            kind,
        } => MirInstr::StoreBe {
            address: reg(*address),
            value: reg(*value),
            kind: *kind,
        },
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => MirInstr::MemCopy {
            dest: reg(*dest),
            source: reg(*source),
            bytes: *bytes,
        },
        MirInstr::Zero { address, bytes } => MirInstr::Zero {
            address: reg(*address),
            bytes: *bytes,
        },
        MirInstr::BoundsCheck { index, length } => MirInstr::BoundsCheck {
            index: reg(*index),
            length: reg(*length),
        },
        MirInstr::Prefetch { address, locality } => MirInstr::Prefetch {
            address: reg(*address),
            locality: *locality,
        },
        _ => return None,
    })
}
