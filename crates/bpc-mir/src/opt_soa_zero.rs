use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use crate::opt_dom::Dominators;
use crate::opt_soa_addr::AddrFacts;
use crate::opt_soa_fields::scalar_width;
use crate::opt_soa_model::{Prologue, PrologueState, SlotInfo, SlotLayout};
use crate::opt_soa_zero_ranges::{
    Flat, ZeroRanges, apply_write, classify, simulate_call, simulate_zero, source_zero,
};
use std::collections::HashMap;

struct Sim<'a> {
    function: &'a MirFunction,
    facts: &'a AddrFacts,
    layout: &'a SlotLayout,
    used: &'a [bool],
    consts: &'a HashMap<MirVReg, i64>,
    states: HashMap<MirSlotId, ZeroRanges>,
}

impl Sim<'_> {
    fn store(&mut self, address: MirVReg, value: MirVReg, width: Option<u64>) -> bool {
        let candidate = self.layout.slot;
        match classify(self.facts, address) {
            Flat::Slot(slot, offset) => {
                let Some(width) = width else {
                    if slot == candidate {
                        return false;
                    }
                    self.states.remove(&slot);
                    return true;
                };
                let zero = self.consts.get(&value).copied() == Some(0);
                apply_write(
                    self.function,
                    &mut self.states,
                    slot,
                    offset,
                    width,
                    zero,
                    candidate,
                )
            }
            Flat::Indexed(slot) => {
                if slot == candidate {
                    return false;
                }
                self.states.remove(&slot);
                true
            }
            Flat::Other => true,
        }
    }

    fn copy(&mut self, dest: MirVReg, source: MirVReg, length: u64) -> bool {
        let candidate = self.layout.slot;
        let dest_flat = classify(self.facts, dest);
        let source_flat = classify(self.facts, source);
        let Some(zero) = source_zero(
            self.function,
            self.layout,
            &self.states,
            source_flat,
            length,
        ) else {
            return false;
        };
        match dest_flat {
            Flat::Slot(slot, offset) => apply_write(
                self.function,
                &mut self.states,
                slot,
                offset,
                length,
                zero,
                candidate,
            ),
            Flat::Indexed(slot) => {
                if slot == candidate {
                    return false;
                }
                self.states.remove(&slot);
                true
            }
            Flat::Other => true,
        }
    }

    fn load(&self, address: MirVReg, dest: MirVReg) -> bool {
        match classify(self.facts, address) {
            Flat::Slot(slot, _) if slot == self.layout.slot => {
                !self.used.get(dest.index()).copied().unwrap_or(true)
            }
            Flat::Indexed(slot) if slot == self.layout.slot => false,
            _ => true,
        }
    }

    fn instr(&mut self, instr: &MirInstr) -> bool {
        match instr {
            MirInstr::Zero { address, bytes } => simulate_zero(
                self.function,
                &mut self.states,
                self.facts,
                self.layout.slot,
                *address,
                *bytes,
            ),
            MirInstr::Store {
                address, value, ty, ..
            } => self.store(*address, *value, scalar_width(ty)),
            MirInstr::StoreBe {
                address,
                value,
                kind,
                ..
            } => self.store(*address, *value, Some(kind.size())),
            MirInstr::MemCopy {
                dest,
                source,
                bytes,
            } => self.copy(*dest, *source, *bytes),
            MirInstr::Load { address, dest, .. } | MirInstr::LoadBe { address, dest, .. } => {
                self.load(*address, *dest)
            }
            _ if simulate_call(instr) => {
                self.states.clear();
                true
            }
            _ => true,
        }
    }

    fn block(&mut self, block: usize, prefix_end: usize) -> Option<PrologueState> {
        let current = self.function.blocks.get(block)?;
        if prefix_end >= current.instrs.len() {
            return None;
        }
        for instr in &current.instrs[..=prefix_end] {
            if !self.instr(instr) {
                return None;
            }
        }
        let ranges = self.states.get(&self.layout.slot)?;
        if !ranges.covers(self.layout.slot_bytes) {
            return None;
        }
        Some(PrologueState::Region(Prologue { block, prefix_end }))
    }
}

pub fn validate_prologue(
    function: &MirFunction,
    facts: &AddrFacts,
    layout: &SlotLayout,
    info: &SlotInfo,
    used: &[bool],
    consts: &HashMap<MirVReg, i64>,
    dom: &Dominators,
) -> Option<PrologueState> {
    if info.unindexed_writes.is_empty() {
        if !info.unindexed_reads.is_empty() {
            return None;
        }
        return Some(PrologueState::Unwritten);
    }
    let (block, _) = *info.unindexed_writes.first()?;
    if info
        .unindexed_writes
        .iter()
        .any(|(other, _)| *other != block)
    {
        return None;
    }
    let prefix_end = info
        .unindexed_writes
        .iter()
        .filter(|(other, _)| *other == block)
        .map(|(_, index)| *index)
        .max()?;
    if info
        .access_blocks
        .iter()
        .any(|&access| !dom.dominates(block, access))
    {
        return None;
    }
    if info
        .indexed_ops
        .iter()
        .any(|(other, index)| *other == block && *index <= prefix_end)
    {
        return None;
    }
    if info
        .unindexed_reads
        .iter()
        .any(|(other, index)| *other != block || *index > prefix_end)
    {
        return None;
    }
    let mut sim = Sim {
        function,
        facts,
        layout,
        used,
        consts,
        states: HashMap::new(),
    };
    sim.block(block, prefix_end)
}
