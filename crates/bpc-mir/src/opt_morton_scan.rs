use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub enum Role {
    Base(usize),
    Derived(usize),
}

#[derive(Clone, Copy)]
pub enum DerivKind {
    Offset(i64),
    Index { index: MirVReg, scale: u32 },
}

pub struct Derived {
    pub slot: usize,
    pub block: usize,
    pub pos: usize,
    pub kind: DerivKind,
    pub used: bool,
}

pub struct SlotState {
    pub rejected: bool,
    pub elem: Option<u64>,
}

pub struct ScanResult {
    pub derived: Vec<Derived>,
    pub links: Vec<Vec<usize>>,
}

pub fn merge_linked_widths(states: &mut [SlotState], links: &[Vec<usize>]) {
    let mut seen = vec![false; states.len()];
    for start in 0..states.len() {
        if seen.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut component = Vec::new();
        let mut stack = vec![start];
        if let Some(flag) = seen.get_mut(start) {
            *flag = true;
        }
        while let Some(node) = stack.pop() {
            component.push(node);
            if let Some(neighbors) = links.get(node) {
                for &next in neighbors {
                    if let Some(flag) = seen.get_mut(next)
                        && !*flag
                    {
                        *flag = true;
                        stack.push(next);
                    }
                }
            }
        }
        if component.len() < 2 {
            continue;
        }
        let rejected = component
            .iter()
            .any(|slot| states.get(*slot).is_none_or(|state| state.rejected));
        if rejected {
            continue;
        }
        let mut found: Option<u64> = None;
        let mut conflict = false;
        for slot in &component {
            if let Some(elem) = states.get(*slot).and_then(|state| state.elem) {
                if matches!(found, Some(previous) if previous != elem) {
                    conflict = true;
                    break;
                }
                found = Some(elem);
            }
        }
        if conflict {
            for slot in &component {
                if let Some(state) = states.get_mut(*slot) {
                    state.rejected = true;
                }
            }
            continue;
        }
        if let Some(elem) = found {
            for slot in &component {
                if let Some(state) = states.get_mut(*slot)
                    && state.elem.is_none()
                {
                    state.elem = Some(elem);
                }
            }
        }
    }
}

pub fn collect_roles(
    function: &MirFunction,
    roles: &mut HashMap<MirVReg, Role>,
    states: &mut [SlotState],
) {
    for block in &function.blocks {
        for instr in &block.instrs {
            let MirInstr::SlotAddr { dest, slot } = instr else {
                continue;
            };
            let index = slot.index();
            let Some(state) = states.get_mut(index) else {
                continue;
            };
            if function.params.contains(dest) {
                state.rejected = true;
            } else if let Some(existing) = roles.remove(dest) {
                state.rejected = true;
                if let Role::Base(previous) = existing
                    && let Some(previous_state) = states.get_mut(previous)
                {
                    previous_state.rejected = true;
                }
            } else {
                roles.insert(*dest, Role::Base(index));
            }
        }
    }
}
