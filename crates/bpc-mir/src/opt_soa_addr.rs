use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr};
use crate::opt_string_cfg::{instr_uses, term_uses};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IndexRef {
    pub reg: MirVReg,
    pub scale: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Addr {
    pub slot: MirSlotId,
    pub base_reg: MirVReg,
    pub offset: i64,
    pub index: Option<IndexRef>,
    pub tail: i64,
}

#[derive(Clone, Copy)]
enum Def {
    Slot(MirSlotId),
    Copy(MirVReg),
    Offset(MirVReg, i64),
    Index(MirVReg, MirVReg, u32),
}

pub struct AddrFacts {
    pub addrs: HashMap<MirVReg, Addr>,
    pub unsafe_slots: HashSet<MirSlotId>,
}

impl AddrFacts {
    pub fn build(function: &MirFunction) -> Self {
        let counts = definition_counts(function);
        let mut defs: HashMap<MirVReg, Def> = HashMap::new();
        let mut unsafe_slots = HashSet::new();
        for block in &function.blocks {
            for instr in &block.instrs {
                let def = match instr {
                    MirInstr::SlotAddr { dest, slot } => (*dest, Def::Slot(*slot)),
                    MirInstr::Copy { dest, source } => (*dest, Def::Copy(*source)),
                    MirInstr::Offset { dest, base, bytes } => (*dest, Def::Offset(*base, *bytes)),
                    MirInstr::Index {
                        dest,
                        base,
                        index,
                        scale,
                    } => (*dest, Def::Index(*base, *index, *scale)),
                    _ => continue,
                };
                if counts.get(&def.0).copied().unwrap_or(0) != 1 {
                    if let Def::Slot(slot) = def.1 {
                        unsafe_slots.insert(slot);
                    }
                    continue;
                }
                defs.insert(def.0, def.1);
            }
        }
        let mut memo: HashMap<MirVReg, Option<Addr>> = HashMap::new();
        for &reg in defs.keys() {
            let mut visiting = HashSet::new();
            let _ = resolve(reg, &defs, &mut memo, &mut visiting);
        }
        let addrs: HashMap<MirVReg, Addr> = memo
            .into_iter()
            .filter_map(|(reg, value)| value.map(|addr| (reg, addr)))
            .collect();
        validate_derivations(function, &counts, &addrs, &mut unsafe_slots);
        collect_escapes(function, &addrs, &mut unsafe_slots);
        Self {
            addrs,
            unsafe_slots,
        }
    }

    pub fn resolve(&self, reg: MirVReg) -> Option<Addr> {
        self.addrs.get(&reg).copied()
    }
}

fn definition_counts(function: &MirFunction) -> HashMap<MirVReg, usize> {
    let mut counts = HashMap::new();
    for &param in function.params.iter().chain(function.sret.iter()) {
        *counts.entry(param).or_insert(0) += 1;
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                *counts.entry(dest).or_insert(0) += 1;
            }
        }
    }
    counts
}

fn resolve(
    reg: MirVReg,
    defs: &HashMap<MirVReg, Def>,
    memo: &mut HashMap<MirVReg, Option<Addr>>,
    visiting: &mut HashSet<MirVReg>,
) -> Option<Addr> {
    if let Some(cached) = memo.get(&reg).copied() {
        return cached;
    }
    if !visiting.insert(reg) {
        return None;
    }
    let result = match defs.get(&reg).copied()? {
        Def::Slot(slot) => Some(Addr {
            slot,
            base_reg: reg,
            offset: 0,
            index: None,
            tail: 0,
        }),
        Def::Copy(source) => resolve(source, defs, memo, visiting),
        Def::Offset(base, bytes) => resolve(base, defs, memo, visiting).and_then(|mut addr| {
            if addr.index.is_none() {
                addr.offset = addr.offset.checked_add(bytes)?;
            } else {
                addr.tail = addr.tail.checked_add(bytes)?;
            }
            Some(addr)
        }),
        Def::Index(base, index, scale) => resolve(base, defs, memo, visiting).and_then(|addr| {
            if addr.index.is_some() {
                return None;
            }
            Some(Addr {
                index: Some(IndexRef { reg: index, scale }),
                tail: 0,
                ..addr
            })
        }),
    };
    visiting.remove(&reg);
    memo.insert(reg, result);
    result
}

fn mark_slot(reg: MirVReg, addrs: &HashMap<MirVReg, Addr>, unsafe_slots: &mut HashSet<MirSlotId>) {
    if let Some(addr) = addrs.get(&reg) {
        unsafe_slots.insert(addr.slot);
    }
}

fn validate_derivations(
    function: &MirFunction,
    counts: &HashMap<MirVReg, usize>,
    addrs: &HashMap<MirVReg, Addr>,
    unsafe_slots: &mut HashSet<MirSlotId>,
) {
    for block in &function.blocks {
        for instr in &block.instrs {
            match instr {
                MirInstr::Offset { dest, base, .. } | MirInstr::Copy { dest, source: base } => {
                    mark_bad_derivation(*dest, *base, counts, addrs, unsafe_slots);
                }
                MirInstr::Index {
                    dest, base, index, ..
                } => {
                    mark_bad_derivation(*dest, *base, counts, addrs, unsafe_slots);
                    if addrs.contains_key(index) {
                        mark_slot(*base, addrs, unsafe_slots);
                        mark_slot(*index, addrs, unsafe_slots);
                    }
                }
                MirInstr::SlotAddr { dest, slot }
                    if counts.get(dest).copied().unwrap_or(0) != 1 =>
                {
                    unsafe_slots.insert(*slot);
                }
                _ => {}
            }
        }
    }
}

fn mark_bad_derivation(
    dest: MirVReg,
    source: MirVReg,
    counts: &HashMap<MirVReg, usize>,
    addrs: &HashMap<MirVReg, Addr>,
    unsafe_slots: &mut HashSet<MirSlotId>,
) {
    let Some(addr) = addrs.get(&source) else {
        return;
    };
    let single = counts.get(&dest).copied().unwrap_or(0) == 1;
    let same = addrs
        .get(&dest)
        .is_some_and(|value| value.slot == addr.slot);
    if !single || !same {
        unsafe_slots.insert(addr.slot);
    }
}

fn collect_escapes(
    function: &MirFunction,
    addrs: &HashMap<MirVReg, Addr>,
    unsafe_slots: &mut HashSet<MirSlotId>,
) {
    for block in &function.blocks {
        for instr in &block.instrs {
            collect_instr_escapes(instr, addrs, unsafe_slots);
        }
        for reg in term_uses(block.terminator.as_ref()) {
            mark_slot(reg, addrs, unsafe_slots);
        }
    }
}

fn collect_instr_escapes(
    instr: &MirInstr,
    addrs: &HashMap<MirVReg, Addr>,
    unsafe_slots: &mut HashSet<MirSlotId>,
) {
    match instr {
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            if addrs.contains_key(value) {
                mark_slot(*value, addrs, unsafe_slots);
                mark_slot(*address, addrs, unsafe_slots);
            }
        }
        MirInstr::Index { base, index, .. } => {
            if addrs.contains_key(index) {
                mark_slot(*base, addrs, unsafe_slots);
                mark_slot(*index, addrs, unsafe_slots);
            }
        }
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            mark_slot(*callee, addrs, unsafe_slots);
            for &arg in args {
                mark_slot(arg, addrs, unsafe_slots);
            }
            if let Some(sret) = sret {
                mark_slot(*sret, addrs, unsafe_slots);
            }
        }
        MirInstr::BoundsCheck { index, length } => {
            mark_slot(*index, addrs, unsafe_slots);
            mark_slot(*length, addrs, unsafe_slots);
        }
        MirInstr::Copy { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Load { .. }
        | MirInstr::LoadBe { .. }
        | MirInstr::Zero { .. }
        | MirInstr::Prefetch { .. }
        | MirInstr::MemCopy { .. } => {}
        _ => {
            for reg in instr_uses(instr) {
                mark_slot(reg, addrs, unsafe_slots);
            }
        }
    }
}
