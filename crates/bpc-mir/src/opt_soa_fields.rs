use crate::ids::MirSlotId;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_soa_addr::AddrFacts;
use crate::opt_soa_model::{FieldLayout, SlotLayout};
use bpc_typecheck::Ty;
use std::collections::BTreeMap;

pub fn scalar_width(ty: &Ty) -> Option<u64> {
    match ty {
        Ty::Int(kind) => Some(kind.size()),
        Ty::F32 => Some(4),
        Ty::F64 => Some(8),
        Ty::Bool => Some(1),
        _ => None,
    }
}

pub fn infer_layout(
    function: &MirFunction,
    facts: &AddrFacts,
    slot: MirSlotId,
) -> Option<SlotLayout> {
    if facts.unsafe_slots.contains(&slot) {
        return None;
    }
    let slot_bytes = u64::from(function.slots.get(slot.index())?.bytes);
    if slot_bytes == 0 {
        return None;
    }
    let elem_size = infer_elem_size(facts, slot)?;
    if slot_bytes % elem_size != 0 {
        return None;
    }
    let count = slot_bytes / elem_size;
    if count < 2 {
        return None;
    }
    let fields = collect_fields(function, facts, slot, elem_size)?;
    if fields.is_empty() {
        return None;
    }
    let layouts = pack_fields(&fields, count, slot_bytes)?;
    Some(SlotLayout {
        slot,
        elem_size,
        count,
        slot_bytes,
        fields: layouts,
    })
}

fn infer_elem_size(facts: &AddrFacts, slot: MirSlotId) -> Option<u64> {
    let mut elem_size: Option<u64> = None;
    for addr in facts.addrs.values() {
        if addr.slot != slot {
            continue;
        }
        let Some(index) = addr.index else {
            continue;
        };
        if facts.addrs.contains_key(&index.reg) {
            return None;
        }
        let scale = u64::from(index.scale);
        if scale == 0 {
            return None;
        }
        if elem_size.is_some_and(|known| known != scale) {
            return None;
        }
        elem_size = Some(scale);
    }
    elem_size
}

fn access_width(instr: &MirInstr) -> Option<(crate::ids::MirVReg, u64)> {
    match instr {
        MirInstr::Load { address, ty, .. } | MirInstr::Store { address, ty, .. } => {
            Some((*address, scalar_width(ty)?))
        }
        MirInstr::LoadBe { address, kind, .. } | MirInstr::StoreBe { address, kind, .. } => {
            Some((*address, kind.size()))
        }
        _ => None,
    }
}

fn field_entry(fields: &mut BTreeMap<u64, u64>, offset: u64, width: u64) -> Option<()> {
    if let Some(existing) = fields.get_mut(&offset) {
        if *existing != width {
            return None;
        }
        return Some(());
    }
    fields.insert(offset, width);
    Some(())
}

fn collect_fields(
    function: &MirFunction,
    facts: &AddrFacts,
    slot: MirSlotId,
    elem_size: u64,
) -> Option<BTreeMap<u64, u64>> {
    let mut fields = BTreeMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            let Some((address, width)) = access_width(instr) else {
                continue;
            };
            let Some(addr) = facts.resolve(address) else {
                continue;
            };
            if addr.slot != slot || addr.index.is_none() {
                continue;
            }
            if addr.offset != 0 || addr.tail < 0 {
                return None;
            }
            let tail = u64::try_from(addr.tail).ok()?;
            if tail.checked_add(width)? > elem_size || width >= elem_size {
                return None;
            }
            field_entry(&mut fields, tail, width)?;
        }
    }
    Some(fields)
}

fn pack_fields(
    fields: &BTreeMap<u64, u64>,
    count: u64,
    slot_bytes: u64,
) -> Option<Vec<FieldLayout>> {
    let mut layouts = Vec::with_capacity(fields.len());
    let mut previous_end = 0_u64;
    let mut previous_offset: Option<u64> = None;
    let mut next = 0_u64;
    for (&old_offset, &size) in fields {
        if previous_offset.is_some_and(|previous| previous != old_offset)
            && old_offset < previous_end
        {
            return None;
        }
        if !size.is_power_of_two() {
            return None;
        }
        let array_offset = next.checked_add(size - 1)? / size * size;
        let length = count.checked_mul(size)?;
        next = array_offset.checked_add(length)?;
        if next > slot_bytes {
            return None;
        }
        previous_end = old_offset.checked_add(size)?;
        previous_offset = Some(old_offset);
        layouts.push(FieldLayout {
            old_offset,
            size,
            scale: u32::try_from(size).ok()?,
            array_offset,
        });
    }
    Some(layouts)
}
