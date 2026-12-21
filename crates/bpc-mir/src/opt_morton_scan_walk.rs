use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_morton_scan::{DerivKind, Derived, Role, ScanResult, SlotState};
use crate::opt_string_cfg::{instr_uses, term_uses};
use bpc_typecheck::Ty;
use std::collections::HashMap;

fn slot_of(role: Role, derived: &[Derived]) -> Option<usize> {
    match role {
        Role::Base(slot) => Some(slot),
        Role::Derived(id) => derived.get(id).map(|entry| entry.slot),
    }
}

fn reject_reg(
    reg: MirVReg,
    roles: &HashMap<MirVReg, Role>,
    derived: &[Derived],
    states: &mut [SlotState],
) {
    if let Some(role) = roles.get(&reg).copied()
        && let Some(slot) = slot_of(role, derived)
        && let Some(state) = states.get_mut(slot)
    {
        state.rejected = true;
    }
}

fn record_width(states: &mut [SlotState], slot: usize, ty: &Ty) {
    let Some(state) = states.get_mut(slot) else {
        return;
    };
    if state.rejected {
        return;
    }
    if matches!(ty, Ty::Void) {
        return;
    }
    let width = ty.fixed_bytes();
    if !matches!(width, Some(1 | 2 | 4 | 8)) {
        state.rejected = true;
        return;
    }
    if let Some(existing) = state.elem {
        if Some(existing) != width {
            state.rejected = true;
        }
    } else {
        state.elem = width;
    }
}

fn use_address(
    address: MirVReg,
    ty: &Ty,
    roles: &HashMap<MirVReg, Role>,
    derived: &mut [Derived],
    states: &mut [SlotState],
) {
    match roles.get(&address).copied() {
        Some(Role::Base(slot)) => record_width(states, slot, ty),
        Some(Role::Derived(id)) => {
            if let Some(entry) = derived.get_mut(id) {
                entry.used = true;
                let slot = entry.slot;
                record_width(states, slot, ty);
            }
        }
        None => {}
    }
}

struct Scanner<'a> {
    function: &'a MirFunction,
    roles: HashMap<MirVReg, Role>,
    derived: Vec<Derived>,
    links: Vec<Vec<usize>>,
    states: &'a mut [SlotState],
}

impl Scanner<'_> {
    fn insert_derived(
        &mut self,
        block: usize,
        pos: usize,
        dest: MirVReg,
        base: MirVReg,
        kind: DerivKind,
    ) {
        let Some(role) = self.roles.get(&base).copied() else {
            return;
        };
        let Some(slot) = slot_of(role, &self.derived) else {
            return;
        };
        if matches!(role, Role::Derived(_)) || self.roles.contains_key(&dest) {
            if let Some(state) = self.states.get_mut(slot) {
                state.rejected = true;
            }
            return;
        }
        let id = self.derived.len();
        self.derived.push(Derived {
            slot,
            block,
            pos,
            kind,
            used: false,
        });
        self.roles.insert(dest, Role::Derived(id));
    }

    fn handle_memcopy(&mut self, dest: MirVReg, source: MirVReg, bytes: u64) {
        let left = self.roles.get(&dest).copied();
        let right = self.roles.get(&source).copied();
        match (left, right) {
            (Some(Role::Base(first)), Some(Role::Base(second)))
                if first < self.states.len() && second < self.states.len() =>
            {
                let first_size = self
                    .function
                    .slots
                    .get(first)
                    .map_or(0, |slot| u64::from(slot.bytes));
                let second_size = self
                    .function
                    .slots
                    .get(second)
                    .map_or(0, |slot| u64::from(slot.bytes));
                if first_size != bytes || second_size != bytes {
                    self.states[first].rejected = true;
                    self.states[second].rejected = true;
                    return;
                }
                if first != second {
                    self.links[first].push(second);
                    self.links[second].push(first);
                }
            }
            _ => {
                reject_reg(dest, &self.roles, &self.derived, self.states);
                reject_reg(source, &self.roles, &self.derived, self.states);
            }
        }
    }

    fn handle_instr(&mut self, block_index: usize, pos: usize, instr: &MirInstr) {
        if let Some(dest) = crate::opt::defined_vreg(instr)
            && !matches!(instr, MirInstr::SlotAddr { .. })
            && self.roles.contains_key(&dest)
        {
            reject_reg(dest, &self.roles, &self.derived, self.states);
        }
        match instr {
            MirInstr::SlotAddr { .. } => {}
            MirInstr::Load { address, ty, .. } => {
                use_address(*address, ty, &self.roles, &mut self.derived, self.states);
            }
            MirInstr::Store { address, value, ty } => {
                use_address(*address, ty, &self.roles, &mut self.derived, self.states);
                reject_reg(*value, &self.roles, &self.derived, self.states);
            }
            MirInstr::Zero { address, bytes } => self.handle_zero(*address, *bytes),
            MirInstr::LoadBe { address, .. }
            | MirInstr::StoreBe { address, .. }
            | MirInstr::Prefetch { address, .. } => {
                reject_reg(*address, &self.roles, &self.derived, self.states);
            }
            MirInstr::MemCopy {
                dest,
                source,
                bytes,
            } => self.handle_memcopy(*dest, *source, *bytes),
            MirInstr::Offset {
                dest, base, bytes, ..
            } => self.insert_derived(block_index, pos, *dest, *base, DerivKind::Offset(*bytes)),
            MirInstr::Index {
                dest,
                base,
                index,
                scale,
            } => {
                reject_reg(*index, &self.roles, &self.derived, self.states);
                self.insert_derived(
                    block_index,
                    pos,
                    *dest,
                    *base,
                    DerivKind::Index {
                        index: *index,
                        scale: *scale,
                    },
                );
            }
            other => {
                for reg in instr_uses(other) {
                    reject_reg(reg, &self.roles, &self.derived, self.states);
                }
            }
        }
    }

    fn handle_zero(&mut self, address: MirVReg, bytes: u64) {
        match self.roles.get(&address).copied() {
            Some(Role::Base(slot)) => {
                let size = self
                    .function
                    .slots
                    .get(slot)
                    .map_or(0, |entry| u64::from(entry.bytes));
                if bytes != size
                    && let Some(state) = self.states.get_mut(slot)
                {
                    state.rejected = true;
                }
            }
            Some(Role::Derived(_)) => {
                reject_reg(address, &self.roles, &self.derived, self.states);
            }
            None => {}
        }
    }
}

pub fn scan_blocks(
    function: &MirFunction,
    base_roles: &HashMap<MirVReg, Role>,
    states: &mut [SlotState],
) -> ScanResult {
    let mut scanner = Scanner {
        function,
        roles: base_roles.clone(),
        derived: Vec::new(),
        links: vec![Vec::new(); states.len()],
        states,
    };
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (pos, instr) in block.instrs.iter().enumerate() {
            scanner.handle_instr(block_index, pos, instr);
        }
        for reg in term_uses(block.terminator.as_ref()) {
            reject_reg(reg, &scanner.roles, &scanner.derived, scanner.states);
        }
    }
    ScanResult {
        derived: scanner.derived,
        links: scanner.links,
    }
}
