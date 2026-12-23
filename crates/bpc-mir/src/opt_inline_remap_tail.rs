use crate::ids::{MirSlotId, MirVReg};
use crate::ir::MirInstr;
use crate::opt_inline_remap::{remap_opt, remap_vreg};
use std::collections::HashMap;

pub fn remap_instr_rest(
    instr: &MirInstr,
    map: &HashMap<MirVReg, MirVReg>,
    slot_base: usize,
) -> MirInstr {
    if let Some(mapped) = remap_vector(instr, map) {
        return mapped;
    }
    if let Some(mapped) = remap_instr_call(instr, map, slot_base) {
        return mapped;
    }
    if let Some(mapped) = remap_instr_memory(instr, map) {
        return mapped;
    }
    instr.clone()
}

fn remap_instr_call(
    instr: &MirInstr,
    map: &HashMap<MirVReg, MirVReg>,
    slot_base: usize,
) -> Option<MirInstr> {
    match instr {
        MirInstr::Call {
            dest,
            callee,
            args,
            sret,
        } => Some(MirInstr::Call {
            dest: remap_opt(*dest, map),
            callee: remap_vreg(*callee, map),
            args: args.iter().map(|arg| remap_vreg(*arg, map)).collect(),
            sret: remap_opt(*sret, map),
        }),
        MirInstr::SlotAddr { dest, slot } => Some(MirInstr::SlotAddr {
            dest: remap_vreg(*dest, map),
            slot: MirSlotId::new(slot.index().saturating_add(slot_base)),
        }),
        MirInstr::GlobalAddr { dest, global } => Some(MirInstr::GlobalAddr {
            dest: remap_vreg(*dest, map),
            global: *global,
        }),
        MirInstr::Offset { dest, base, bytes } => Some(MirInstr::Offset {
            dest: remap_vreg(*dest, map),
            base: remap_vreg(*base, map),
            bytes: *bytes,
        }),
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => Some(MirInstr::Index {
            dest: remap_vreg(*dest, map),
            base: remap_vreg(*base, map),
            index: remap_vreg(*index, map),
            scale: *scale,
        }),
        _ => None,
    }
}

fn remap_instr_memory(instr: &MirInstr, map: &HashMap<MirVReg, MirVReg>) -> Option<MirInstr> {
    match instr {
        MirInstr::Load { dest, address, ty } => Some(MirInstr::Load {
            dest: remap_vreg(*dest, map),
            address: remap_vreg(*address, map),
            ty: ty.clone(),
        }),
        MirInstr::Store { address, value, ty } => Some(MirInstr::Store {
            address: remap_vreg(*address, map),
            value: remap_vreg(*value, map),
            ty: ty.clone(),
        }),
        MirInstr::LoadBe {
            dest,
            address,
            kind,
        } => Some(MirInstr::LoadBe {
            dest: remap_vreg(*dest, map),
            address: remap_vreg(*address, map),
            kind: *kind,
        }),
        MirInstr::StoreBe {
            address,
            value,
            kind,
        } => Some(MirInstr::StoreBe {
            address: remap_vreg(*address, map),
            value: remap_vreg(*value, map),
            kind: *kind,
        }),
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => Some(MirInstr::MemCopy {
            dest: remap_vreg(*dest, map),
            source: remap_vreg(*source, map),
            bytes: *bytes,
        }),
        MirInstr::Zero { address, bytes } => Some(MirInstr::Zero {
            address: remap_vreg(*address, map),
            bytes: *bytes,
        }),
        MirInstr::BoundsCheck { index, length } => Some(MirInstr::BoundsCheck {
            index: remap_vreg(*index, map),
            length: remap_vreg(*length, map),
        }),
        MirInstr::Opaque { dest, name, def } => Some(MirInstr::Opaque {
            dest: remap_vreg(*dest, map),
            name: name.clone(),
            def: *def,
        }),
        MirInstr::ReadEvent { dest, events } => Some(MirInstr::ReadEvent {
            dest: remap_vreg(*dest, map),
            events: events.clone(),
        }),
        _ => None,
    }
}

fn remap_vector(instr: &MirInstr, map: &HashMap<MirVReg, MirVReg>) -> Option<MirInstr> {
    match instr {
        MirInstr::VectorBinary {
            dest,
            op,
            left,
            right,
            ty,
        } => Some(MirInstr::VectorBinary {
            dest: remap_vreg(*dest, map),
            op: *op,
            left: remap_vreg(*left, map),
            right: remap_vreg(*right, map),
            ty: ty.clone(),
        }),
        MirInstr::VectorSimd {
            dest,
            kind,
            left,
            right,
            ty,
        } => Some(MirInstr::VectorSimd {
            dest: remap_vreg(*dest, map),
            kind: *kind,
            left: remap_vreg(*left, map),
            right: remap_vreg(*right, map),
            ty: ty.clone(),
        }),
        MirInstr::VectorUnary {
            dest,
            op,
            operand,
            ty,
        } => Some(MirInstr::VectorUnary {
            dest: remap_vreg(*dest, map),
            op: *op,
            operand: remap_vreg(*operand, map),
            ty: ty.clone(),
        }),
        MirInstr::VectorCompare {
            dest,
            op,
            left,
            right,
            ty,
        } => Some(MirInstr::VectorCompare {
            dest: remap_vreg(*dest, map),
            op: *op,
            left: remap_vreg(*left, map),
            right: remap_vreg(*right, map),
            ty: ty.clone(),
        }),
        MirInstr::ScanEq {
            dest,
            source,
            byte,
            ty,
        } => Some(MirInstr::ScanEq {
            dest: remap_vreg(*dest, map),
            source: remap_vreg(*source, map),
            byte: remap_vreg(*byte, map),
            ty: ty.clone(),
        }),
        MirInstr::ShuffleLut {
            dest,
            data,
            table,
            ty,
        } => Some(MirInstr::ShuffleLut {
            dest: remap_vreg(*dest, map),
            data: remap_vreg(*data, map),
            table: remap_vreg(*table, map),
            ty: ty.clone(),
        }),
        _ => None,
    }
}
