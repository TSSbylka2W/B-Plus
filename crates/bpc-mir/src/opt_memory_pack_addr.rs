use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use bpc_hir::GlobalId;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BaseRef {
    Slot(MirSlotId),
    Global(GlobalId),
    Unknown,
}

#[derive(Clone, Copy, Debug)]
pub struct Resolved {
    pub base: BaseRef,
    pub offset: Option<i64>,
}

pub struct AddrInfo {
    bases: Vec<BaseRef>,
    offsets: Vec<Option<i64>>,
    complete: bool,
}

impl AddrInfo {
    pub fn analyze(function: &MirFunction) -> Self {
        let count = function.vregs.len();
        let mut def_counts = vec![0_u32; count];
        for param in &function.params {
            bump(&mut def_counts, *param);
        }
        for block in &function.blocks {
            for instr in &block.instrs {
                if let Some(dest) = crate::opt::defined_vreg(instr) {
                    bump(&mut def_counts, dest);
                }
            }
        }
        let mut bases = vec![BaseRef::Unknown; count];
        let mut offsets = vec![None; count];
        let limit = count.saturating_add(1).min(8192);
        let mut complete = false;
        for _ in 0..limit {
            let mut changed = false;
            for block in &function.blocks {
                for instr in &block.instrs {
                    let Some(dest) = crate::opt::defined_vreg(instr) else {
                        continue;
                    };
                    if def_counts.get(dest.index()).copied() != Some(1) {
                        continue;
                    }
                    let next = derive(instr, &bases, &offsets);
                    if bases.get(dest.index()) != Some(&next.base)
                        || offsets.get(dest.index()) != Some(&next.offset)
                    {
                        if let Some(slot) = bases.get_mut(dest.index()) {
                            *slot = next.base;
                        }
                        if let Some(slot) = offsets.get_mut(dest.index()) {
                            *slot = next.offset;
                        }
                        changed = true;
                    }
                }
            }
            if !changed {
                complete = true;
                break;
            }
        }
        Self {
            bases,
            offsets,
            complete,
        }
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    pub fn resolve(&self, reg: MirVReg) -> Resolved {
        Resolved {
            base: self
                .bases
                .get(reg.index())
                .copied()
                .unwrap_or(BaseRef::Unknown),
            offset: self.offsets.get(reg.index()).copied().flatten(),
        }
    }

    pub fn slot(&self, reg: MirVReg) -> Option<MirSlotId> {
        match self.resolve(reg).base {
            BaseRef::Slot(slot) => Some(slot),
            _ => None,
        }
    }

    pub fn is_exact_slot(&self, reg: MirVReg) -> Option<(MirSlotId, i64)> {
        let resolved = self.resolve(reg);
        match resolved.base {
            BaseRef::Slot(slot) => resolved.offset.map(|offset| (slot, offset)),
            _ => None,
        }
    }
}

fn bump(counts: &mut [u32], reg: MirVReg) {
    if let Some(slot) = counts.get_mut(reg.index()) {
        *slot = slot.saturating_add(1);
    }
}

fn derive(instr: &MirInstr, bases: &[BaseRef], offsets: &[Option<i64>]) -> Resolved {
    match instr {
        MirInstr::SlotAddr { slot, .. } => Resolved {
            base: BaseRef::Slot(*slot),
            offset: Some(0),
        },
        MirInstr::GlobalAddr { global, .. } => Resolved {
            base: BaseRef::Global(*global),
            offset: Some(0),
        },
        MirInstr::Copy { source, .. } => Resolved {
            base: bases
                .get(source.index())
                .copied()
                .unwrap_or(BaseRef::Unknown),
            offset: offsets.get(source.index()).copied().flatten(),
        },
        MirInstr::Offset { base, bytes, .. } => {
            let parent = bases.get(base.index()).copied().unwrap_or(BaseRef::Unknown);
            let offset = offsets
                .get(base.index())
                .copied()
                .flatten()
                .and_then(|value| value.checked_add(*bytes));
            Resolved {
                base: parent,
                offset,
            }
        }
        MirInstr::Index { base, scale, .. } => {
            let parent = bases.get(base.index()).copied().unwrap_or(BaseRef::Unknown);
            let offset = if *scale == 0 {
                offsets.get(base.index()).copied().flatten()
            } else {
                None
            };
            Resolved {
                base: parent,
                offset,
            }
        }
        _ => Resolved {
            base: BaseRef::Unknown,
            offset: None,
        },
    }
}

pub fn single_consts(function: &MirFunction) -> HashMap<MirVReg, i64> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        bump(&mut counts, *param);
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                bump(&mut counts, dest);
            }
        }
    }
    let mut consts = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Const {
                dest,
                value: MirConst::Int(bits),
            } = instr
                && counts.get(dest.index()).copied() == Some(1)
            {
                consts.insert(*dest, bits.cast_signed());
            }
        }
    }
    consts
}

pub fn terminator_uses(terminator: Option<&MirTerminator>) -> Vec<MirVReg> {
    match terminator {
        Some(MirTerminator::Branch { condition, .. }) => vec![*condition],
        Some(MirTerminator::Return(Some(value))) => vec![*value],
        _ => Vec::new(),
    }
}
