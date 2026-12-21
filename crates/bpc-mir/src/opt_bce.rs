mod opt_bce_scan;

use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_bce_refine::{Compare, refine};
use crate::opt_dom::Dominators;
use crate::opt_range::{Range, get, transfer_instr};
use bpc_parser::ast::BinaryOp;
use opt_bce_scan::{block_compares, block_products, compare_thresholds, widen_range};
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
    let count = function.vregs.len();
    let blocks = function.blocks.len();
    if count == 0 || blocks == 0 {
        return vec![None; blocks];
    }
    let compares = block_compares(function);
    let products = block_products(function);
    let thresholds = compare_thresholds(function);
    let dominators = Dominators::compute(function);
    solve(function, &compares, &products, &thresholds, &dominators)
}

fn proven(state: &[Range], index: MirVReg, length: MirVReg) -> bool {
    let index = get(state, index);
    let length = get(state, length);
    index.lo >= 0 && length.lo > 0 && index.hi < length.lo
}

fn solve(
    function: &MirFunction,
    compares: &[HashMap<MirVReg, Compare>],
    products: &[HashMap<MirVReg, (MirVReg, MirVReg)>],
    thresholds: &[i64],
    dominators: &Dominators,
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
            transfer_instr(instr, &mut state);
        }
        let Some(terminator) = &block.terminator else {
            continue;
        };
        let map = compares.get(index);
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
                if refine_branch(&mut then_state, map, *condition, true, block_products) {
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
                if refine_branch(&mut else_state, map, *condition, false, block_products) {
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
    narrow(function, compares, products, &mut states);
    states
}

fn refine_branch(
    state: &mut [Range],
    map: Option<&HashMap<MirVReg, Compare>>,
    condition: MirVReg,
    positive: bool,
    products: Option<&HashMap<MirVReg, (MirVReg, MirVReg)>>,
) -> bool {
    let Some(compare) = map.and_then(|map| map.get(&condition).copied()) else {
        return true;
    };
    if compare.op != BinaryOp::LogicalAnd {
        return refine(state, Some(compare), positive, products);
    }
    if !positive {
        return true;
    }
    refine_branch(state, map, compare.left, true, products)
        && refine_branch(state, map, compare.right, true, products)
}

fn narrow(
    function: &MirFunction,
    compares: &[HashMap<MirVReg, Compare>],
    products: &[HashMap<MirVReg, (MirVReg, MirVReg)>],
    states: &mut [Option<Vec<Range>>],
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
                transfer_instr(instr, &mut state);
            }
            let Some(terminator) = &block.terminator else {
                continue;
            };
            let map = compares.get(index);
            let block_products = products.get(index);
            match terminator {
                MirTerminator::Goto(target) => add_incoming(&mut next, target.index(), &state),
                MirTerminator::Branch {
                    condition,
                    then_block,
                    else_block,
                } => {
                    let mut then_state = state.clone();
                    if refine_branch(&mut then_state, map, *condition, true, block_products) {
                        add_incoming(&mut next, then_block.index(), &then_state);
                    }
                    let mut else_state = state;
                    if refine_branch(&mut else_state, map, *condition, false, block_products) {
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
