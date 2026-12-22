use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use crate::opt_stream_fusion_ops::collect_uses;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Addr {
    pub root: MirSlotId,
    pub offset: i128,
    pub terms: Vec<(MirVReg, i128)>,
}

pub fn analyze(function: &MirFunction) -> HashMap<MirVReg, Addr> {
    let defs = definition_counts(function);
    let copies = copy_aliases(function, &defs);
    let mut addrs = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            let Some(dest) = crate::opt_stream_fusion_ops::instr_dest(instr) else {
                continue;
            };
            if defs.get(&dest).copied() != Some(1) {
                continue;
            }
            let value = match instr {
                MirInstr::SlotAddr { slot, .. } => Some(Addr {
                    root: *slot,
                    offset: 0,
                    terms: Vec::new(),
                }),
                MirInstr::Copy { source, .. } => addrs.get(source).cloned(),
                MirInstr::Offset { base, bytes, .. } => addrs.get(base).cloned().map(|mut addr| {
                    addr.offset += i128::from(*bytes);
                    addr
                }),
                MirInstr::Index {
                    base, index, scale, ..
                } => addrs.get(base).cloned().map(|mut addr| {
                    let canonical = canonical_index(&copies, *index);
                    addr.terms.push((canonical, i128::from(*scale)));
                    addr
                }),
                _ => None,
            };
            if let Some(value) = value {
                addrs.insert(dest, value);
            }
        }
    }
    addrs
}

fn definition_counts(function: &MirFunction) -> HashMap<MirVReg, usize> {
    let mut counts = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt_stream_fusion_ops::instr_dest(instr) {
                *counts.entry(dest).or_insert(0) += 1;
            }
        }
    }
    counts
}

fn copy_aliases(
    function: &MirFunction,
    defs: &HashMap<MirVReg, usize>,
) -> HashMap<MirVReg, MirVReg> {
    let mut copies = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Copy { dest, source } = instr
                && defs.get(dest).copied() == Some(1)
            {
                copies.insert(*dest, *source);
            }
        }
    }
    copies
}

fn canonical_index(copies: &HashMap<MirVReg, MirVReg>, index: MirVReg) -> MirVReg {
    let mut current = index;
    for _ in 0..16 {
        match copies.get(&current) {
            Some(next) if *next != current => current = *next,
            _ => break,
        }
    }
    current
}

pub fn unsafe_slots(function: &MirFunction, addrs: &HashMap<MirVReg, Addr>) -> HashSet<MirSlotId> {
    let mut unsafe_slots = HashSet::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            let mut used = HashSet::new();
            collect_uses(instr, &mut used);
            let mut allowed = HashSet::new();
            match instr {
                MirInstr::Copy { source, .. } => {
                    allowed.insert(*source);
                }
                MirInstr::Offset { base, .. } | MirInstr::Index { base, .. } => {
                    allowed.insert(*base);
                }
                MirInstr::Load { address, .. }
                | MirInstr::LoadBe { address, .. }
                | MirInstr::Zero { address, .. }
                | MirInstr::Store { address, .. }
                | MirInstr::StoreBe { address, .. }
                | MirInstr::Prefetch { address, .. } => {
                    allowed.insert(*address);
                }
                MirInstr::MemCopy { dest, source, .. } => {
                    allowed.insert(*dest);
                    allowed.insert(*source);
                }
                _ => {}
            }
            for reg in used {
                if allowed.contains(&reg) {
                    continue;
                }
                if let Some(addr) = addrs.get(&reg) {
                    unsafe_slots.insert(addr.root);
                }
            }
            let propagated = matches!(
                instr,
                MirInstr::Copy { .. } | MirInstr::Offset { .. } | MirInstr::Index { .. }
            );
            if propagated && let Some(dest) = crate::opt_stream_fusion_ops::instr_dest(instr) {
                let mut sources = HashSet::new();
                match instr {
                    MirInstr::Copy { source, .. } => {
                        sources.insert(*source);
                    }
                    MirInstr::Offset { base, .. } | MirInstr::Index { base, .. } => {
                        sources.insert(*base);
                    }
                    _ => {}
                }
                for source in sources {
                    if let Some(addr) = addrs.get(&source)
                        && addrs.get(&dest).map(|value| value.root) != Some(addr.root)
                    {
                        unsafe_slots.insert(addr.root);
                    }
                }
            }
        }
        if let Some(terminator) = block.terminator.as_ref() {
            let mut used = HashSet::new();
            match terminator {
                crate::ir::MirTerminator::Branch { condition, .. } => {
                    used.insert(*condition);
                }
                crate::ir::MirTerminator::Return(Some(value)) => {
                    used.insert(*value);
                }
                _ => {}
            }
            for reg in used {
                if let Some(addr) = addrs.get(&reg) {
                    unsafe_slots.insert(addr.root);
                }
            }
        }
    }
    unsafe_slots
}

pub fn has_aliasing_read(
    function: &MirFunction,
    addrs: &HashMap<MirVReg, Addr>,
    slot: MirSlotId,
) -> bool {
    function.blocks.iter().any(|block| {
        block.instrs.iter().any(|instr| match instr {
            MirInstr::LoadBe { address, .. } => {
                addrs.get(address).is_some_and(|addr| addr.root == slot)
            }
            MirInstr::MemCopy { source, .. } => {
                addrs.get(source).is_some_and(|addr| addr.root == slot)
            }
            _ => false,
        })
    })
}
