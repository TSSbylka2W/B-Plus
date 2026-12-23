use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_soa_addr::AddrFacts;
use crate::opt_soa_fields::scalar_width;
use crate::opt_soa_model::{SlotInfo, SlotLayout};

pub fn scan_slot(
    function: &MirFunction,
    facts: &AddrFacts,
    layout: &SlotLayout,
    used: &[bool],
) -> Option<SlotInfo> {
    let mut scan = SlotScan {
        facts,
        layout,
        used,
        info: SlotInfo::default(),
    };
    for (block, current) in function.blocks.iter().enumerate() {
        for (index, instr) in current.instrs.iter().enumerate() {
            scan.instr(block, index, instr)?;
        }
    }
    Some(scan.info)
}

struct SlotScan<'a> {
    facts: &'a AddrFacts,
    layout: &'a SlotLayout,
    used: &'a [bool],
    info: SlotInfo,
}

impl SlotScan<'_> {
    fn instr(&mut self, block: usize, index: usize, instr: &MirInstr) -> Option<()> {
        match instr {
            MirInstr::Load {
                address, dest, ty, ..
            } => self.load(block, index, *address, *dest, scalar_width(ty)),
            MirInstr::LoadBe {
                address,
                dest,
                kind,
                ..
            } => self.load(block, index, *address, *dest, Some(kind.size())),
            MirInstr::Store { address, ty, .. } => {
                self.store(block, index, *address, scalar_width(ty)?)
            }
            MirInstr::StoreBe { address, kind, .. } => {
                self.store(block, index, *address, kind.size())
            }
            MirInstr::Zero { address, bytes } => self.zero(block, index, *address, *bytes),
            MirInstr::Prefetch { address, .. } => self.prefetch(block, index, *address),
            MirInstr::MemCopy {
                dest,
                source,
                bytes,
            } => self.copy(block, index, *dest, *source, *bytes),
            _ => Some(()),
        }
    }

    fn indexed_tail(&self, offset: i64, tail: i64, width: u64) -> Option<u64> {
        if offset != 0 || tail < 0 {
            return None;
        }
        let tail = u64::try_from(tail).ok()?;
        if tail.checked_add(width)? > self.layout.elem_size || width >= self.layout.elem_size {
            return None;
        }
        Some(tail)
    }

    fn load(
        &mut self,
        block: usize,
        index: usize,
        address: MirVReg,
        dest: MirVReg,
        width: Option<u64>,
    ) -> Option<()> {
        let Some(addr) = self.facts.resolve(address) else {
            return Some(());
        };
        if addr.slot != self.layout.slot {
            return Some(());
        }
        if addr.index.is_some() {
            self.indexed_tail(addr.offset, addr.tail, width?)?;
            self.info.mark_indexed(block, index);
            return Some(());
        }
        let bytes = width.unwrap_or(1);
        let offset = self.layout.check_bounds(addr.offset, bytes)?;
        self.info.mark_block(block);
        if self.used.get(dest.index()).copied().unwrap_or(true) {
            let width = width?;
            self.layout.constant_field(offset, width)?;
        }
        Some(())
    }

    fn store(&mut self, block: usize, index: usize, address: MirVReg, width: u64) -> Option<()> {
        let Some(addr) = self.facts.resolve(address) else {
            return Some(());
        };
        if addr.slot != self.layout.slot {
            return Some(());
        }
        if addr.index.is_some() {
            self.indexed_tail(addr.offset, addr.tail, width)?;
            self.info.mark_indexed(block, index);
            return Some(());
        }
        self.layout.check_bounds(addr.offset, width)?;
        self.info.mark_block(block);
        self.info.unindexed_writes.push((block, index));
        Some(())
    }

    fn zero(&mut self, block: usize, index: usize, address: MirVReg, bytes: u64) -> Option<()> {
        let Some(addr) = self.facts.resolve(address) else {
            return Some(());
        };
        if addr.slot != self.layout.slot {
            return Some(());
        }
        if addr.index.is_some() {
            return None;
        }
        let offset = self.layout.check_bounds(addr.offset, bytes)?;
        self.info.mark_block(block);
        if offset != 0 || bytes < self.layout.slot_bytes {
            self.info.unindexed_writes.push((block, index));
        }
        Some(())
    }

    fn prefetch(&mut self, block: usize, index: usize, address: MirVReg) -> Option<()> {
        let Some(addr) = self.facts.resolve(address) else {
            return Some(());
        };
        if addr.slot != self.layout.slot {
            return Some(());
        }
        if addr.index.is_none() {
            self.info.mark_block(block);
            return Some(());
        }
        if addr.offset != 0 || addr.tail < 0 {
            return None;
        }
        let tail = u64::try_from(addr.tail).ok()?;
        if tail >= self.layout.elem_size {
            return None;
        }
        self.info.mark_indexed(block, index);
        Some(())
    }

    fn copy(
        &mut self,
        block: usize,
        index: usize,
        dest: MirVReg,
        source: MirVReg,
        bytes: u64,
    ) -> Option<()> {
        if let Some(addr) = self.facts.resolve(dest)
            && addr.slot == self.layout.slot
        {
            if addr.index.is_some() {
                return None;
            }
            self.layout.check_bounds(addr.offset, bytes)?;
            self.info.mark_block(block);
            self.info.unindexed_writes.push((block, index));
        }
        if let Some(addr) = self.facts.resolve(source)
            && addr.slot == self.layout.slot
        {
            if addr.index.is_some() {
                return None;
            }
            self.layout.check_bounds(addr.offset, bytes)?;
            self.info.mark_block(block);
            self.info.unindexed_reads.push((block, index));
        }
        Some(())
    }
}
