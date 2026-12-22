mod opt_bce_scan;

use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_bce_refine::Compare;
use crate::opt_dom::Dominators;
use crate::opt_range::{CallContext, Range, transfer_instr, transfer_instr_with};
use opt_bce_scan::{
    CompareScope, block_compares, block_products, compare_thresholds, global_compares, proven,
    refine_branch, widen_range,
};
use std::collections::HashMap;

pub fn eliminate_bounds_checks(function: &mut MirFunction) {
    let blocks = function.blocks.len();
    let states = range_states(function);
    for block_index in 0..blocks {
        let Some(mut state) = states.get(block_index).cloned().flatten() else {
            continue;
        };
        let Some(block) = function.blocks.get_mut(block_index) else {
            continue;
        };
        let mut kept = Vec::with_capacity(block.instrs.len());
        for instr in block.instrs.drain(..) {
            let remove = match &instr {
                MirInstr::BoundsCheck { index, length } => proven(&state, *index, *length),
                _ => false,
            };
            if !remove {
                transfer_instr(&instr, &mut state);
                kept.push(instr);
            }
        }
        block.instrs = kept;
    }
}

pub fn range_states(function: &MirFunction) -> Vec<Option<Vec<Range>>> {
    range_states_with(function, None)
}

pub fn range_states_with(
    function: &MirFunction,
    calls: Option<&CallContext<'_>>,
) -> Vec<Option<Vec<Range>>> {
    let count = function.vregs.len();
    let blocks = function.blocks.len();
    if count == 0 || blocks == 0 {
        return vec![None; blocks];
    }
    let compares = block_compares(function);
    let global_compares = global_compares(function, &compares);
    let products = block_products(function);
    let thresholds = compare_thresholds(function);
    let dominators = Dominators::compute(function);
    let mut states = solve(
        function,
        &compares,
        &global_compares,
        &products,
        &thresholds,
        &dominators,
        calls,
    );
    narrow(
        function,
        &compares,
        &global_compares,
        &products,
        &dominators,
        &mut states,
        calls,
    );
    states
}

fn solve(
    function: &MirFunction,
    compares: &[HashMap<MirVReg, Compare>],
    global_compares: &HashMap<MirVReg, (usize, Compare)>,
    products: &[HashMap<MirVReg, (MirVReg, MirVReg)>],
    thresholds: &[i64],
    dominators: &Dominators,
    calls: Option<&CallContext<'_>>,
) -> Vec<Option<Vec<Range>>> {
    let blocks = function.blocks.len();
    let mut states: Vec<Option<Vec<Range>>> = vec![None; blocks];
    let entry = function.entry.index();
    if let Some(slot) = states.get_mut(entry) {
        *slot = Some(crate::opt_range::entry_state(function));
    }
    let mut queued = vec![false; blocks];
    let mut work = Vec::new();
    if entry < blocks {
        queued[entry] = true;
        work.push(entry);
    }
    while let Some(index) = work.pop() {
        if let Some(slot) = queued.get_mut(index) {
            *slot = false;
        }
        let Some(input) = states.get(index).cloned().flatten() else {
            continue;
        };
        let Some(block) = function.blocks.get(index) else {
            continue;
        };
        let mut state = input;
        for instr in &block.instrs {
            transfer_instr_with(instr, &mut state, calls);
        }
        let Some(terminator) = &block.terminator else {
            continue;
        };
        let scope = CompareScope {
            local: compares.get(index),
            global: global_compares,
            dominators,
            block: index,
        };
        let block_products = products.get(index);
        match terminator {
            MirTerminator::Goto(target) => {
                let target = target.index();
                let widen = dominators.dominates(target, index);
                propagate(
                    &mut states,
                    &mut queued,
                    &mut work,
                    target,
                    state,
                    widen,
                    thresholds,
                );
            }
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let mut then_state = state.clone();
                if refine_branch(&mut then_state, &scope, *condition, true, block_products) {
                    let target = then_block.index();
                    let widen = dominators.dominates(target, index);
                    propagate(
                        &mut states,
                        &mut queued,
                        &mut work,
                        target,
                        then_state,
                        widen,
                        thresholds,
                    );
                }
                let mut else_state = state;
                if refine_branch(&mut else_state, &scope, *condition, false, block_products) {
                    let target = else_block.index();
                    let widen = dominators.dominates(target, index);
                    propagate(
                        &mut states,
                        &mut queued,
                        &mut work,
                        target,
                        else_state,
                        widen,
                        thresholds,
                    );
                }
            }
            _ => {}
        }
    }
    states
}

fn narrow(
    function: &MirFunction,
    compares: &[HashMap<MirVReg, Compare>],
    global_compares: &HashMap<MirVReg, (usize, Compare)>,
    products: &[HashMap<MirVReg, (MirVReg, MirVReg)>],
    dominators: &Dominators,
    states: &mut [Option<Vec<Range>>],
    calls: Option<&CallContext<'_>>,
) {
    let blocks = function.blocks.len();
    for _ in 0..8 {
        let mut next: Vec<Option<Vec<Range>>> = vec![None; blocks];
        for index in 0..blocks {
            let Some(input) = states.get(index).cloned().flatten() else {
                continue;
            };
            let Some(block) = function.blocks.get(index) else {
                continue;
            };
            let mut state = input;
            for instr in &block.instrs {
                transfer_instr_with(instr, &mut state, calls);
            }
            let Some(terminator) = &block.terminator else {
                continue;
            };
            let scope = CompareScope {
                local: compares.get(index),
                global: global_compares,
                dominators,
                block: index,
            };
            let block_products = products.get(index);
            match terminator {
                MirTerminator::Goto(target) => add_incoming(&mut next, target.index(), &state),
                MirTerminator::Branch {
                    condition,
                    then_block,
                    else_block,
                } => {
                    let mut then_state = state.clone();
                    if refine_branch(&mut then_state, &scope, *condition, true, block_products) {
                        add_incoming(&mut next, then_block.index(), &then_state);
                    }
                    let mut else_state = state;
                    if refine_branch(&mut else_state, &scope, *condition, false, block_products) {
                        add_incoming(&mut next, else_block.index(), &else_state);
                    }
                }
                _ => {}
            }
        }
        let mut changed = false;
        for index in 0..blocks {
            let (Some(current), Some(incoming)) = (states[index].as_mut(), next[index].as_ref())
            else {
                continue;
            };
            for (slot, value) in current.iter_mut().zip(incoming) {
                let lo = slot.lo.max(value.lo);
                let hi = slot.hi.min(value.hi);
                if lo <= hi && (lo != slot.lo || hi != slot.hi) {
                    *slot = Range { lo, hi };
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn add_incoming(next: &mut [Option<Vec<Range>>], target: usize, state: &[Range]) {
    let Some(slot) = next.get_mut(target) else {
        return;
    };
    match slot {
        None => *slot = Some(state.to_vec()),
        Some(current) => {
            for (value, incoming) in current.iter_mut().zip(state) {
                *value = value.union(*incoming);
            }
        }
    }
}

fn propagate(
    states: &mut [Option<Vec<Range>>],
    queued: &mut [bool],
    work: &mut Vec<usize>,
    target: usize,
    incoming: Vec<Range>,
    widen: bool,
    thresholds: &[i64],
) {
    let Some(slot) = states.get_mut(target) else {
        return;
    };
    let changed = match slot {
        None => {
            *slot = Some(incoming);
            true
        }
        Some(current) => merge(current, &incoming, widen, thresholds),
    };
    if changed && queued.get(target).copied() == Some(false) {
        if let Some(mark) = queued.get_mut(target) {
            *mark = true;
        }
        work.push(target);
    }
}

fn merge(current: &mut [Range], incoming: &[Range], widen: bool, thresholds: &[i64]) -> bool {
    let mut changed = false;
    for (index, value) in incoming.iter().enumerate() {
        let Some(slot) = current.get_mut(index) else {
            continue;
        };
        let merged = if widen {
            widen_range(*slot, *value, thresholds)
        } else {
            slot.union(*value)
        };
        if merged != *slot {
            *slot = merged;
            changed = true;
        }
    }
    changed
}
