use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use crate::opt_soa_addr::AddrFacts;
use crate::opt_soa_model::SlotLayout;
use std::collections::HashMap;

#[derive(Default)]
pub struct ZeroRanges {
    ranges: Vec<(u64, u64)>,
}

impl ZeroRanges {
    pub fn add(&mut self, start: u64, end: u64) {
        if start >= end {
            return;
        }
        self.ranges.push((start, end));
        self.ranges.sort_unstable();
        let mut merged: Vec<(u64, u64)> = Vec::with_capacity(self.ranges.len());
        for &(begin, finish) in &self.ranges {
            if let Some(last) = merged.last_mut()
                && begin <= last.1
            {
                last.1 = last.1.max(finish);
                continue;
            }
            merged.push((begin, finish));
        }
        self.ranges = merged;
    }

    pub fn remove(&mut self, start: u64, end: u64) {
        if start >= end {
            return;
        }
        let mut kept = Vec::with_capacity(self.ranges.len() + 1);
        for &(begin, finish) in &self.ranges {
            if finish <= start || begin >= end {
                kept.push((begin, finish));
                continue;
            }
            if begin < start {
                kept.push((begin, start));
            }
            if finish > end {
                kept.push((end, finish));
            }
        }
        self.ranges = kept;
    }

    pub fn contains(&self, start: u64, end: u64) -> bool {
        if start >= end {
            return true;
        }
        self.ranges
            .iter()
            .any(|&(begin, finish)| begin <= start && end <= finish)
    }

    pub fn covers(&self, end: u64) -> bool {
        self.contains(0, end)
    }
}

#[derive(Clone, Copy)]
pub enum Flat {
    Slot(MirSlotId, u64),
    Indexed(MirSlotId),
    Other,
}

pub fn classify(facts: &AddrFacts, reg: MirVReg) -> Flat {
    let Some(addr) = facts.resolve(reg) else {
        return Flat::Other;
    };
    if addr.index.is_some() {
        return Flat::Indexed(addr.slot);
    }
    if addr.offset < 0 {
        return Flat::Other;
    }
    u64::try_from(addr.offset).map_or(Flat::Other, |offset| Flat::Slot(addr.slot, offset))
}

fn slot_bytes(function: &MirFunction, slot: MirSlotId) -> Option<u64> {
    function
        .slots
        .get(slot.index())
        .map(|info| u64::from(info.bytes))
}

pub fn apply_write(
    function: &MirFunction,
    states: &mut HashMap<MirSlotId, ZeroRanges>,
    slot: MirSlotId,
    offset: u64,
    length: u64,
    zero: bool,
    candidate: MirSlotId,
) -> bool {
    if length == 0 {
        return true;
    }
    let Some(bytes) = slot_bytes(function, slot) else {
        return slot != candidate;
    };
    let Some(end) = offset.checked_add(length) else {
        return slot != candidate;
    };
    if end > bytes {
        if slot == candidate {
            return false;
        }
        states.remove(&slot);
        return true;
    }
    let ranges = states.entry(slot).or_default();
    if zero {
        ranges.add(offset, end);
    } else {
        ranges.remove(offset, end);
    }
    true
}

pub fn source_zero(
    function: &MirFunction,
    layout: &SlotLayout,
    states: &HashMap<MirSlotId, ZeroRanges>,
    source: Flat,
    length: u64,
) -> Option<bool> {
    match source {
        Flat::Slot(slot, offset) => {
            if let Some(bytes) = slot_bytes(function, slot)
                && offset.checked_add(length).is_none_or(|end| end > bytes)
            {
                return if slot == layout.slot {
                    None
                } else {
                    Some(false)
                };
            }
            let zero = states
                .get(&slot)
                .is_some_and(|ranges| ranges.contains(offset, offset.saturating_add(length)));
            if slot == layout.slot && !zero {
                return None;
            }
            Some(zero)
        }
        Flat::Indexed(slot) => {
            if slot == layout.slot {
                None
            } else {
                Some(false)
            }
        }
        Flat::Other => Some(false),
    }
}

pub fn simulate_zero(
    function: &MirFunction,
    states: &mut HashMap<MirSlotId, ZeroRanges>,
    facts: &AddrFacts,
    candidate: MirSlotId,
    address: MirVReg,
    bytes: u64,
) -> bool {
    match classify(facts, address) {
        Flat::Slot(slot, offset) => {
            apply_write(function, states, slot, offset, bytes, true, candidate)
        }
        Flat::Indexed(slot) => {
            if slot == candidate {
                return false;
            }
            states.remove(&slot);
            true
        }
        Flat::Other => true,
    }
}

pub fn simulate_call(instr: &MirInstr) -> bool {
    matches!(
        instr,
        MirInstr::Call { .. } | MirInstr::Opaque { .. } | MirInstr::ReadEvent { .. }
    )
}
