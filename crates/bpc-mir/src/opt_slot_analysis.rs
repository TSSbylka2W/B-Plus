use crate::ids::{MirSlotId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use bpc_hir::GlobalId;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Base {
    Slot(MirSlotId),
    Global(GlobalId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UseKind {
    Read,
    Write,
    Other,
}

#[derive(Clone, Copy)]
pub struct AddrDef {
    pub block: usize,
    pub pos: usize,
    pub vreg: MirVReg,
}

#[derive(Clone, Copy)]
pub struct UseInfo {
    pub block: usize,
    pub pos: usize,
    pub kind: UseKind,
}

#[derive(Clone, Copy)]
pub enum BaseDef {
    Slot(MirSlotId),
    Global(GlobalId),
    Derived(MirVReg),
    Unknown,
}

#[derive(Default)]
pub struct Analysis {
    pub slot_defs: HashMap<MirSlotId, Vec<AddrDef>>,
    pub slot_of_vreg: HashMap<MirVReg, (MirSlotId, usize, usize)>,
    pub vreg_uses: HashMap<MirVReg, Vec<UseInfo>>,
    pub def_counts: Vec<u32>,
    pub def_locs: HashMap<MirVReg, (usize, usize)>,
    pub base_defs: HashMap<MirVReg, BaseDef>,
}

impl Analysis {
    pub fn build(function: &MirFunction) -> Self {
        let mut analysis = Self {
            def_counts: vec![0; function.vregs.len()],
            ..Self::default()
        };
        for param in &function.params {
            analysis.bump_def(*param);
        }
        if let Some(sret) = function.sret {
            analysis.bump_def(sret);
        }
        for (block_index, block) in function.blocks.iter().enumerate() {
            for (pos, instr) in block.instrs.iter().enumerate() {
                if let Some(dest) = defined_vreg(instr) {
                    analysis.bump_def(dest);
                    if analysis.def_counts.get(dest.index()).copied() == Some(1) {
                        analysis.def_locs.insert(dest, (block_index, pos));
                    } else {
                        analysis.def_locs.remove(&dest);
                    }
                }
                analysis.collect_instr(block_index, pos, instr);
            }
            if let Some(term) = &block.terminator {
                analysis.collect_terminator(block_index, block.instrs.len(), term);
            }
        }
        analysis.collect_bases(function);
        analysis
    }

    pub fn uses(&self, reg: MirVReg) -> Option<&[UseInfo]> {
        self.vreg_uses.get(&reg).map(Vec::as_slice)
    }

    pub fn visible_use(usage: &UseInfo) -> (usize, usize, UseKind) {
        (usage.block, usage.pos, usage.kind)
    }

    fn bump_def(&mut self, reg: MirVReg) {
        if let Some(count) = self.def_counts.get_mut(reg.index()) {
            *count = count.saturating_add(1);
        }
    }

    fn add_use(&mut self, reg: MirVReg, block: usize, pos: usize, kind: UseKind) {
        self.vreg_uses
            .entry(reg)
            .or_default()
            .push(UseInfo { block, pos, kind });
    }

    fn collect_instr(&mut self, block: usize, pos: usize, instr: &MirInstr) {
        match instr {
            MirInstr::SlotAddr { dest, slot } => {
                self.slot_defs.entry(*slot).or_default().push(AddrDef {
                    block,
                    pos,
                    vreg: *dest,
                });
                self.slot_of_vreg.insert(*dest, (*slot, block, pos));
            }
            MirInstr::MemCopy { dest, source, .. } => {
                self.add_use(*dest, block, pos, UseKind::Write);
                self.add_use(*source, block, pos, UseKind::Read);
            }
            MirInstr::VectorBinary {
                dest, left, right, ..
            }
            | MirInstr::VectorSimd {
                dest, left, right, ..
            } => {
                self.add_use(*dest, block, pos, UseKind::Write);
                self.add_use(*left, block, pos, UseKind::Read);
                self.add_use(*right, block, pos, UseKind::Read);
            }
            MirInstr::VectorUnary { dest, operand, .. } => {
                self.add_use(*dest, block, pos, UseKind::Write);
                self.add_use(*operand, block, pos, UseKind::Read);
            }
            MirInstr::VectorCompare { left, right, .. } => {
                self.add_use(*left, block, pos, UseKind::Read);
                self.add_use(*right, block, pos, UseKind::Read);
            }
            MirInstr::ScanEq {
                dest, source, byte, ..
            } => {
                self.add_use(*dest, block, pos, UseKind::Write);
                self.add_use(*source, block, pos, UseKind::Read);
                self.add_use(*byte, block, pos, UseKind::Other);
            }
            MirInstr::ShuffleLut {
                dest, data, table, ..
            } => {
                self.add_use(*dest, block, pos, UseKind::Write);
                self.add_use(*data, block, pos, UseKind::Read);
                self.add_use(*table, block, pos, UseKind::Read);
            }
            MirInstr::Load { address, .. }
            | MirInstr::LoadBe { address, .. }
            | MirInstr::Prefetch { address, .. } => {
                self.add_use(*address, block, pos, UseKind::Read);
            }
            MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
                self.add_use(*address, block, pos, UseKind::Write);
                self.add_use(*value, block, pos, UseKind::Other);
            }
            MirInstr::Zero { address, .. } => {
                self.add_use(*address, block, pos, UseKind::Write);
            }
            MirInstr::Offset { base, .. } => self.add_use(*base, block, pos, UseKind::Other),
            MirInstr::Index { base, index, .. } => {
                self.add_use(*base, block, pos, UseKind::Other);
                self.add_use(*index, block, pos, UseKind::Other);
            }
            MirInstr::Copy { source, .. }
            | MirInstr::Unary {
                operand: source, ..
            } => {
                self.add_use(*source, block, pos, UseKind::Other);
            }
            MirInstr::Cast { operand, .. } => self.add_use(*operand, block, pos, UseKind::Other),
            MirInstr::Binary { left, right, .. } | MirInstr::MulHigh { left, right, .. } => {
                self.add_use(*left, block, pos, UseKind::Other);
                self.add_use(*right, block, pos, UseKind::Other);
            }
            MirInstr::Call {
                callee, args, sret, ..
            } => self.collect_call(block, pos, *callee, args, *sret),
            MirInstr::BoundsCheck { index, length } => {
                self.add_use(*index, block, pos, UseKind::Other);
                self.add_use(*length, block, pos, UseKind::Other);
            }
            MirInstr::Select {
                condition,
                then_value,
                else_value,
                ..
            } => {
                self.add_use(*condition, block, pos, UseKind::Other);
                self.add_use(*then_value, block, pos, UseKind::Other);
                self.add_use(*else_value, block, pos, UseKind::Other);
            }
            MirInstr::Const { .. }
            | MirInstr::FuncAddr { .. }
            | MirInstr::GlobalAddr { .. }
            | MirInstr::Opaque { .. }
            | MirInstr::ReadEvent { .. } => {}
        }
    }

    fn collect_call(
        &mut self,
        block: usize,
        pos: usize,
        callee: MirVReg,
        args: &[MirVReg],
        sret: Option<MirVReg>,
    ) {
        self.add_use(callee, block, pos, UseKind::Other);
        for arg in args {
            self.add_use(*arg, block, pos, UseKind::Other);
        }
        if let Some(value) = sret {
            self.add_use(value, block, pos, UseKind::Other);
        }
    }

    fn collect_terminator(&mut self, block: usize, pos: usize, term: &MirTerminator) {
        match term {
            MirTerminator::Branch { condition, .. } => {
                self.add_use(*condition, block, pos, UseKind::Other);
            }
            MirTerminator::Return(Some(value)) => {
                self.add_use(*value, block, pos, UseKind::Other);
            }
            _ => {}
        }
    }

    fn collect_bases(&mut self, function: &MirFunction) {
        for block in &function.blocks {
            for instr in &block.instrs {
                let Some(dest) = defined_vreg(instr) else {
                    continue;
                };
                if self.def_counts.get(dest.index()).copied() != Some(1) {
                    continue;
                }
                let base = match instr {
                    MirInstr::SlotAddr { slot, .. } => BaseDef::Slot(*slot),
                    MirInstr::GlobalAddr { global, .. } => BaseDef::Global(*global),
                    MirInstr::Offset { base, .. }
                    | MirInstr::Index { base, .. }
                    | MirInstr::Copy { source: base, .. } => BaseDef::Derived(*base),
                    _ => BaseDef::Unknown,
                };
                self.base_defs.insert(dest, base);
            }
        }
    }
}
