use crate::ir::{MirFunction, MirTerminator};
use crate::opt_galois_widen::{collect_thresholds, narrow_fact, widen_fact};
use crate::opt_lattice::Fact;
use crate::opt_lattice_transfer::{entry_state, transfer_instr};
use crate::opt_range::Range;
use bpc_typecheck::Ty;

const MAX_NARROW_ROUNDS: usize = 4;
const MAX_VISITS: usize = 8_192;
const MAX_FUNCTION_INSTRS: usize = 40_000;

fn join_incoming(target: &mut Option<Vec<Fact>>, incoming: &[Fact]) {
    match target {
        None => *target = Some(incoming.to_vec()),
        Some(current) => {
            for (slot, value) in current.iter_mut().zip(incoming) {
                *slot = slot.join(*value);
            }
        }
    }
}

pub fn narrow_states(function: &MirFunction, states: &mut [Option<Vec<Fact>>]) {
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let blocks = function.blocks.len();
    for _ in 0..MAX_NARROW_ROUNDS {
        let mut next: Vec<Option<Vec<Fact>>> = vec![None; blocks];
        for index in 0..blocks {
            let Some(mut state) = states.get(index).cloned().flatten() else {
                continue;
            };
            let Some(block) = function.blocks.get(index) else {
                continue;
            };
            for instr in &block.instrs {
                transfer_instr(instr, &mut state, &types);
            }
            match &block.terminator {
                Some(MirTerminator::Goto(target)) => {
                    if let Some(slot) = next.get_mut(target.index()) {
                        join_incoming(slot, &state);
                    }
                }
                Some(MirTerminator::Branch {
                    condition,
                    then_block,
                    else_block,
                }) => {
                    let outcome = crate::opt_lattice_transfer::get(&state, *condition).truth();
                    if outcome != Some(true)
                        && let Some(slot) = next.get_mut(else_block.index())
                    {
                        join_incoming(slot, &state);
                    }
                    if outcome != Some(false)
                        && let Some(slot) = next.get_mut(then_block.index())
                    {
                        join_incoming(slot, &state);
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
                let narrowed = narrow_fact(*slot, *value);
                if narrowed != *slot {
                    *slot = narrowed;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

pub fn galois_states(function: &MirFunction) -> Vec<Option<Vec<Fact>>> {
    let blocks = function.blocks.len();
    let mut states: Vec<Option<Vec<Fact>>> = vec![None; blocks];
    let instr_count: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if instr_count > MAX_FUNCTION_INSTRS {
        return states;
    }
    let ranges = crate::opt_bce::range_states(function);
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let entry = function.entry.index();
    if entry >= blocks {
        return states;
    }
    let thresholds = collect_thresholds(function);
    let initial = entry_state(function, &types);
    let initial = refine(initial, ranges.get(entry).and_then(|row| row.as_deref()));
    states[entry] = Some(initial);
    let dominators = crate::opt_dom::Dominators::compute(function);
    let mut queued = vec![false; blocks];
    let mut work = Vec::new();
    queued[entry] = true;
    work.push(entry);
    let mut propagation = Propagation {
        ranges: &ranges,
        thresholds: &thresholds,
        queued: &mut queued,
        work: &mut work,
    };
    let mut visits = 0_usize;
    let mut truncated = false;
    while let Some(index) = propagation.work.pop() {
        if visits >= MAX_VISITS {
            truncated = true;
            break;
        }
        visits = visits.saturating_add(1);
        if let Some(mark) = propagation.queued.get_mut(index) {
            *mark = false;
        }
        let Some(input) = states.get(index).cloned().flatten() else {
            continue;
        };
        let Some(block) = function.blocks.get(index) else {
            continue;
        };
        let mut state = input;
        for instr in &block.instrs {
            transfer_instr(instr, &mut state, &types);
        }
        let Some(terminator) = &block.terminator else {
            continue;
        };
        match terminator {
            MirTerminator::Goto(target) => propagation.propagate(
                &mut states,
                target.index(),
                &state,
                dominators.dominates(target.index(), index),
            ),
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let outcome = crate::opt_lattice_transfer::get(&state, *condition).truth();
                if outcome != Some(false) {
                    propagation.propagate(
                        &mut states,
                        then_block.index(),
                        &state,
                        dominators.dominates(then_block.index(), index),
                    );
                }
                if outcome != Some(true) {
                    propagation.propagate(
                        &mut states,
                        else_block.index(),
                        &state,
                        dominators.dominates(else_block.index(), index),
                    );
                }
            }
            _ => {}
        }
    }
    if truncated {
        return vec![None; blocks];
    }
    narrow_states(function, &mut states);
    states
}

fn refine(facts: Vec<Fact>, ranges: Option<&[Range]>) -> Vec<Fact> {
    let Some(ranges) = ranges else {
        return facts;
    };
    facts
        .into_iter()
        .zip(ranges.iter())
        .map(|(fact, range)| fact.refine_range(*range))
        .collect()
}

struct Propagation<'a> {
    ranges: &'a [Option<Vec<Range>>],
    thresholds: &'a [i64],
    queued: &'a mut [bool],
    work: &'a mut Vec<usize>,
}

impl Propagation<'_> {
    fn propagate(
        &mut self,
        states: &mut [Option<Vec<Fact>>],
        target: usize,
        incoming: &[Fact],
        widen: bool,
    ) {
        let Some(slot) = states.get_mut(target) else {
            return;
        };
        let target_ranges = self.ranges.get(target).and_then(|row| row.as_deref());
        let changed = match slot {
            None => {
                *slot = Some(refine(incoming.to_vec(), target_ranges));
                true
            }
            Some(current) => {
                let merged: Vec<Fact> = current
                    .iter()
                    .zip(incoming.iter())
                    .map(|(left, right)| {
                        if widen {
                            widen_fact(*left, *right, self.thresholds)
                        } else {
                            left.join(*right)
                        }
                    })
                    .collect();
                let refined = refine(merged, target_ranges);
                let changed = refined != *current;
                if changed {
                    *current = refined;
                }
                changed
            }
        };
        if changed
            && let Some(mark) = self.queued.get_mut(target)
            && !*mark
        {
            *mark = true;
            self.work.push(target);
        }
    }
}
