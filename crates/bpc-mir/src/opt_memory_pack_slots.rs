use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use crate::opt_memory_pack_addr::{AddrInfo, terminator_uses};
use bpc_typecheck::Ty;

#[derive(Clone, Copy)]
pub struct WriteEffect {
    pub slot: MirSlotId,
    pub full: bool,
}

#[derive(Default)]
pub struct Effect {
    pub reads: Vec<MirSlotId>,
    pub writes: Vec<WriteEffect>,
}

pub fn analyze_safety(function: &MirFunction, info: &AddrInfo) -> Vec<bool> {
    let mut safe = vec![info.is_complete(); function.slots.len()];
    let defs = definition_counts(function);
    for block in &function.blocks {
        for instr in &block.instrs {
            check_definition(instr, info, &defs, &mut safe);
            check_uses(instr, info, &mut safe);
        }
        for reg in terminator_uses(block.terminator.as_ref()) {
            escape(info, &mut safe, reg);
        }
    }
    safe
}

fn definition_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        if let Some(entry) = counts.get_mut(param.index()) {
            *entry = entry.saturating_add(1);
        }
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr)
                && let Some(entry) = counts.get_mut(dest.index())
            {
                *entry = entry.saturating_add(1);
            }
        }
    }
    counts
}

fn mark_unsafe(safe: &mut [bool], slot: MirSlotId) {
    if let Some(entry) = safe.get_mut(slot.index()) {
        *entry = false;
    }
}

fn escape(info: &AddrInfo, safe: &mut [bool], reg: MirVReg) {
    if let Some(slot) = info.slot(reg) {
        mark_unsafe(safe, slot);
    }
}

fn check_definition(instr: &MirInstr, info: &AddrInfo, defs: &[u32], safe: &mut [bool]) {
    match instr {
        MirInstr::SlotAddr { dest, slot } => {
            let single = defs.get(dest.index()).copied() == Some(1);
            if !single || info.slot(*dest) != Some(*slot) {
                mark_unsafe(safe, *slot);
            }
        }
        MirInstr::Copy { dest, source } => derived_def(info, *dest, info.slot(*source), defs, safe),
        MirInstr::Offset { dest, base, .. } | MirInstr::Index { dest, base, .. } => {
            derived_def(info, *dest, info.slot(*base), defs, safe);
        }
        _ => {}
    }
}

fn derived_def(
    info: &AddrInfo,
    dest: MirVReg,
    source_slot: Option<MirSlotId>,
    defs: &[u32],
    safe: &mut [bool],
) {
    let Some(slot) = source_slot else {
        return;
    };
    if defs.get(dest.index()).copied() != Some(1) || info.slot(dest) != Some(slot) {
        mark_unsafe(safe, slot);
    }
}

fn check_uses(instr: &MirInstr, info: &AddrInfo, safe: &mut [bool]) {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. }
        | MirInstr::Copy { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Load { .. }
        | MirInstr::LoadBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::Zero { .. }
        | MirInstr::Prefetch { .. } => {}
        MirInstr::VectorBinary {
            dest, left, right, ..
        }
        | MirInstr::VectorSimd {
            dest, left, right, ..
        } => {
            let _ = (dest, left, right);
        }
        MirInstr::VectorUnary { dest, operand, .. } => {
            let _ = (dest, operand);
        }
        MirInstr::VectorCompare { left, right, .. } => {
            let _ = (left, right);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            let _ = source;
            escape(info, safe, *byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            let _ = (dest, data, table);
        }
        MirInstr::Index { index, .. } => escape(info, safe, *index),
        MirInstr::Store { value, .. } | MirInstr::StoreBe { value, .. } => {
            escape(info, safe, *value);
        }
        MirInstr::Binary { left, right, .. } | MirInstr::MulHigh { left, right, .. } => {
            escape(info, safe, *left);
            escape(info, safe, *right);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => {
            escape(info, safe, *operand);
        }
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            escape(info, safe, *callee);
            if let Some(sret) = sret {
                escape(info, safe, *sret);
            }
            for arg in args {
                escape(info, safe, *arg);
            }
        }
        MirInstr::BoundsCheck { index, length } => {
            escape(info, safe, *index);
            escape(info, safe, *length);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            escape(info, safe, *condition);
            escape(info, safe, *then_value);
            escape(info, safe, *else_value);
        }
    }
}

fn push_read(effect: &mut Effect, info: &AddrInfo, reg: MirVReg) {
    if let Some(slot) = info.slot(reg) {
        effect.reads.push(slot);
    }
}

fn push_write(
    effect: &mut Effect,
    info: &AddrInfo,
    reg: MirVReg,
    size: Option<u64>,
    slot_bytes: &[u32],
) {
    let Some(slot) = info.slot(reg) else {
        return;
    };
    let full = size.is_some_and(|bytes| {
        info.is_exact_slot(reg) == Some((slot, 0))
            && u64::from(slot_bytes.get(slot.index()).copied().unwrap_or(u32::MAX)) <= bytes
    });
    effect.writes.push(WriteEffect { slot, full });
}

pub fn analyze_effect(instr: &MirInstr, info: &AddrInfo, slot_bytes: &[u32]) -> Effect {
    let mut effect = Effect::default();
    match instr {
        MirInstr::Load { address, .. } | MirInstr::LoadBe { address, .. } => {
            push_read(&mut effect, info, *address);
        }
        MirInstr::Store { address, ty, .. } => {
            push_write(&mut effect, info, *address, ty.fixed_bytes(), slot_bytes);
        }
        MirInstr::StoreBe { address, kind, .. } => {
            let size = Ty::Int(*kind).fixed_bytes();
            push_write(&mut effect, info, *address, size, slot_bytes);
        }
        MirInstr::Zero { address, bytes } => {
            push_write(&mut effect, info, *address, Some(*bytes), slot_bytes);
        }
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => {
            push_read(&mut effect, info, *source);
            push_write(&mut effect, info, *dest, Some(*bytes), slot_bytes);
        }
        MirInstr::VectorBinary {
            dest,
            left,
            right,
            ty,
            ..
        }
        | MirInstr::VectorSimd {
            dest,
            left,
            right,
            ty,
            ..
        } => {
            push_read(&mut effect, info, *left);
            push_read(&mut effect, info, *right);
            push_write(&mut effect, info, *dest, ty.fixed_bytes(), slot_bytes);
        }
        MirInstr::VectorUnary {
            dest, operand, ty, ..
        } => {
            push_read(&mut effect, info, *operand);
            push_write(&mut effect, info, *dest, ty.fixed_bytes(), slot_bytes);
        }
        MirInstr::VectorCompare { left, right, .. } => {
            push_read(&mut effect, info, *left);
            push_read(&mut effect, info, *right);
        }
        MirInstr::ScanEq { source, .. } => push_read(&mut effect, info, *source),
        MirInstr::ShuffleLut {
            dest,
            data,
            table,
            ty,
            ..
        } => {
            push_read(&mut effect, info, *data);
            push_read(&mut effect, info, *table);
            push_write(&mut effect, info, *dest, ty.fixed_bytes(), slot_bytes);
        }
        _ => {}
    }
    effect
}

pub fn analyze_effects(function: &MirFunction, info: &AddrInfo) -> Vec<Vec<Effect>> {
    let slot_bytes: Vec<u32> = function.slots.iter().map(|slot| slot.bytes).collect();
    function
        .blocks
        .iter()
        .map(|block| {
            block
                .instrs
                .iter()
                .map(|instr| analyze_effect(instr, info, &slot_bytes))
                .collect()
        })
        .collect()
}
