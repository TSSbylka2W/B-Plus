use crate::emit::Emitter;
pub use crate::emit_addr_eligible::eligible;
use crate::error::BackendError;
use bpc_mir::{MirInstr, MirVReg};

#[derive(Clone, Copy)]
pub enum DescBase {
    Slot(i32),
    Global(usize),
    VReg(MirVReg),
}

#[derive(Clone, Copy)]
pub struct AddrDesc {
    pub(super) base: DescBase,
    pub(super) index: Option<MirVReg>,
    pub(super) scale: u8,
    pub(super) disp: i32,
}

impl AddrDesc {
    fn roots(self) -> Vec<MirVReg> {
        let mut roots = Vec::new();
        if let DescBase::VReg(reg) = self.base {
            roots.push(reg);
        }
        if let Some(index) = self.index {
            roots.push(index);
        }
        roots
    }
}

impl Emitter<'_> {
    pub(super) fn reset_addrs(&mut self) {
        self.addr_desc.fill(None);
        for list in &mut self.addr_deps {
            list.clear();
        }
    }

    pub(super) fn desc_of(&self, reg: MirVReg) -> Option<AddrDesc> {
        self.addr_desc.get(reg.index()).copied().flatten()
    }

    fn clear_desc(&mut self, index: usize) {
        let Some(desc) = self.addr_desc.get_mut(index).and_then(Option::take) else {
            return;
        };
        for root in desc.roots() {
            if let Some(list) = self.addr_deps.get_mut(root.index()) {
                list.retain(|entry| *entry != index);
            }
        }
    }

    pub(super) fn invalidate_addr(&mut self, reg: MirVReg) {
        let index = reg.index();
        if index >= self.addr_desc.len() {
            return;
        }
        self.clear_desc(index);
        let dependents = self
            .addr_deps
            .get(index)
            .map_or_else(Vec::new, Clone::clone);
        for dependent in dependents {
            self.clear_desc(dependent);
        }
    }

    pub(super) fn set_desc(&mut self, reg: MirVReg, desc: AddrDesc) {
        let index = reg.index();
        if index >= self.addr_desc.len() {
            return;
        }
        self.clear_desc(index);
        for root in desc.roots() {
            if let Some(list) = self.addr_deps.get_mut(root.index())
                && !list.contains(&index)
            {
                list.push(index);
            }
        }
        self.addr_desc[index] = Some(desc);
    }

    pub(super) fn emit_address_instr(
        &mut self,
        instr: &MirInstr,
    ) -> Option<Result<(), BackendError>> {
        match instr {
            MirInstr::SlotAddr { dest, slot } => {
                if !self.addr_ok.get(dest.index()).copied().unwrap_or(false) {
                    return None;
                }
                let disp = *self.slots.get(slot.index())?;
                self.set_desc(
                    *dest,
                    AddrDesc {
                        base: DescBase::Slot(disp),
                        index: None,
                        scale: 1,
                        disp: 0,
                    },
                );
                Some(Ok(()))
            }
            MirInstr::GlobalAddr { dest, global } => {
                if !self.addr_ok.get(dest.index()).copied().unwrap_or(false) {
                    return None;
                }
                let label = self.layout.global_label(*global)?;
                self.set_desc(
                    *dest,
                    AddrDesc {
                        base: DescBase::Global(label),
                        index: None,
                        scale: 1,
                        disp: 0,
                    },
                );
                Some(Ok(()))
            }
            MirInstr::Offset { dest, base, bytes } => {
                if !self.addr_ok.get(dest.index()).copied().unwrap_or(false) {
                    return None;
                }
                if let Some(mut desc) = self.desc_of(*base) {
                    let shifted = i64::from(desc.disp).checked_add(*bytes)?;
                    desc.disp = i32::try_from(shifted).ok()?;
                    self.set_desc(*dest, desc);
                    return Some(Ok(()));
                }
                let disp = i32::try_from(*bytes).ok()?;
                self.set_desc(
                    *dest,
                    AddrDesc {
                        base: DescBase::VReg(*base),
                        index: None,
                        scale: 1,
                        disp,
                    },
                );
                Some(Ok(()))
            }
            MirInstr::Index {
                dest,
                base,
                index,
                scale,
            } => {
                let scale = u8::try_from(*scale)
                    .ok()
                    .filter(|s| matches!(s, 1 | 2 | 4 | 8))?;
                if !self.addr_ok.get(dest.index()).copied().unwrap_or(false) {
                    return None;
                }
                if let Some(mut desc) = self.desc_of(*base) {
                    if desc.index.is_some() || self.desc_of(*index).is_some() {
                        return None;
                    }
                    desc.index = Some(*index);
                    desc.scale = scale;
                    self.set_desc(*dest, desc);
                    return Some(Ok(()));
                }
                if self.desc_of(*index).is_some() {
                    return None;
                }
                self.set_desc(
                    *dest,
                    AddrDesc {
                        base: DescBase::VReg(*base),
                        index: Some(*index),
                        scale,
                        disp: 0,
                    },
                );
                Some(Ok(()))
            }
            _ => None,
        }
    }
}
