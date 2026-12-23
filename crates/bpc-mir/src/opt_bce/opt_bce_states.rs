use super::opt_bce_scan::{
    CompareScope, block_compares, block_products, compare_thresholds, global_compares,
    refine_branch, widen_range,
};
use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirTerminator};
use crate::opt_bce_refine::Compare;
use crate::opt_dom::Dominators;
use crate::opt_range::{CallContext, Range, transfer_instr_slots};
use crate::opt_slot_range::SlotRanges;
use std::collections::HashMap;

const MAX_WORK: usize = 20_000_000;

struct Facts {
    compares: Vec<HashMap<MirVReg, Compare>>,
    global_compares: HashMap<MirVReg, (usize, Compare)>,
    products: Vec<HashMap<MirVReg, (MirVReg, MirVReg)>>,
    thresholds: Vec<i64>,
    dominators: Dominators,
}

impl Facts {
    fn build(function: &MirFunction) -> Self {
        let compares = block_compares(function);
        Self {
            global_compares: global_compares(function, &compares),
            products: block_products(function),
            thresholds: compare_thresholds(function),
            dominators: Dominators::compute(function),
            compares,
        }
    }

    fn scope(&self, block: usize) -> CompareScope<'_> {
        CompareScope {
            local: self.compares.get(block),
            global: &self.global_compares,
            dominators: &self.dominators,
            block,
        }
    }
}

pub fn range_states(
    function: &MirFunction,
    calls: Option<&CallContext<'_>>,
    slots: &SlotRanges,
) -> Vec<Option<Vec<Range>>> {
    let count = function.vregs.len();
    let blocks = function.blocks.len();
    if count == 0 || blocks == 0 {
        return vec![None; blocks];
    }
    if !crate::opt_range::dense_states_allowed(function) {
        return vec![None; blocks];
    }
    let debug = std::env::var_os("BPC_PROFILE_BCE").is_some();
    let start = std::time::Instant::now();
    let facts = Facts::build(function);
    let facts_ms = start.elapsed().as_secs_f64() * 1000.0;
    let start = std::time::Instant::now();
    let Some(mut states) = solve(function, &facts, calls, slots) else {
        return vec![None; blocks];
    };
    let solve_ms = start.elapsed().as_secs_f64() * 1000.0;
    let start = std::time::Instant::now();
    let rounds = narrow(function, &facts, &mut states, calls, slots);
    let narrow_ms = start.elapsed().as_secs_f64() * 1000.0;
    if debug && facts_ms + solve_ms + narrow_ms >= 0.5 {
        let instrs: usize = function.blocks.iter().map(|b| b.instrs.len()).sum();
        eprintln!(
            "BCE slow {}: v={} b={} i={} facts={facts_ms:.3} solve={solve_ms:.3} narrow={narrow_ms:.3} rounds={rounds}",
            function.name,
            function.vregs.len(),
            blocks,
            instrs
        );
    }
    states
}

fn solve(
    function: &MirFunction,
    facts: &Facts,
    calls: Option<&CallContext<'_>>,
    slots: &SlotRanges,
) -> Option<Vec<Option<Vec<Range>>>> {
    let blocks = function.blocks.len();
    let count = function.vregs.len();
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
    let mut work_units = 0_usize;
    let mut visits = 0_usize;
    while let Some(index) = work.pop() {
        visits += 1;
        if let Some(slot) = queued.get_mut(index) {
            *slot = false;
        }
        let Some(block) = function.blocks.get(index) else {
            continue;
        };
        let cost = count.saturating_add(block.instrs.len().saturating_mul(2));
        work_units = work_units.saturating_add(cost);
        if work_units > MAX_WORK {
            return None;
        }
        let Some(input) = states.get(index).cloned().flatten() else {
            continue;
        };
        let mut state = input;
        for instr in &block.instrs {
            transfer_instr_slots(instr, &mut state, calls, Some(slots));
        }
        let Some(terminator) = &block.terminator else {
            continue;
        };
        let scope = facts.scope(index);
        let block_products = facts.products.get(index);
        match terminator {
            MirTerminator::Goto(target) => {
                let target = target.index();
                let widen = facts.dominators.dominates(target, index);
                propagate(
                    &mut states,
                    &mut queued,
                    &mut work,
                    target,
                    state,
                    widen,
                    facts,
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
                    let widen = facts.dominators.dominates(target, index);
                    propagate(
                        &mut states,
                        &mut queued,
                        &mut work,
                        target,
                        then_state,
                        widen,
                        facts,
                    );
                }
                let mut else_state = state;
                if refine_branch(&mut else_state, &scope, *condition, false, block_products) {
                    let target = else_block.index();
                    let widen = facts.dominators.dominates(target, index);
                    propagate(
                        &mut states,
                        &mut queued,
                        &mut work,
                        target,
                        else_state,
                        widen,
                        facts,
                    );
                }
            }
            _ => {}
        }
    }
    if std::env::var_os("BPC_PROFILE_BCE").is_some() && visits > 150 {
        eprintln!(
            "BCE visits {}: visits={visits} work={work_units} v={} b={}",
            function.name,
            count,
            blocks
        );
    }
    Some(states)
}

fn narrow(
    function: &MirFunction,
    facts: &Facts,
    states: &mut [Option<Vec<Range>>],
    calls: Option<&CallContext<'_>>,
    slots: &SlotRanges,
) -> u32 {
    let blocks = function.blocks.len();
    let mut rounds = 0;
    for _ in 0..8 {
        rounds += 1;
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
                transfer_instr_slots(instr, &mut state, calls, Some(slots));
            }
            let Some(terminator) = &block.terminator else {
                continue;
            };
            let scope = facts.scope(index);
            let block_products = facts.products.get(index);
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
    rounds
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
    facts: &Facts,
) {
    let Some(slot) = states.get_mut(target) else {
        return;
    };
    let changed = match slot {
        None => {
            *slot = Some(incoming);
            true
        }
        Some(current) => merge(current, &incoming, widen, &facts.thresholds),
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
