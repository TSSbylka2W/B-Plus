use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirTerminator};
use crate::opt_dom::Dominators;
use crate::opt_galois_widen::{collect_thresholds, narrow_fact, widen_fact};
use crate::opt_lattice::Fact;
use crate::opt_lattice_sparse::{LiveInfo, Scratch, supported_type, transfer_instr};
use crate::opt_range::Range;
use bpc_typecheck::Ty;

const MAX_NARROW_ROUNDS: usize = 4;
const MAX_VISITS: usize = 8_192;
const MAX_WORK: usize = 2_000_000;
const MAX_FUNCTION_INSTRS: usize = 40_000;

pub struct SparseSolution {
    pub live: LiveInfo,
    pub states: Vec<Option<Vec<Fact>>>,
}

struct Seed {
    types: Vec<Ty>,
    states: Vec<Option<Vec<Fact>>>,
    queued: Vec<bool>,
    work: Vec<usize>,
}

fn seed_states(
    function: &MirFunction,
    live: &LiveInfo,
    ranges: &[Option<Vec<Range>>],
    blocks: usize,
) -> Option<Seed> {
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let mut states: Vec<Option<Vec<Fact>>> = vec![None; blocks];
    let entry = function.entry.index();
    let entry_ranges = ranges.get(entry).and_then(|row| row.as_deref());
    let live_entry = live.live_list.get(entry)?;
    let mut initial = Vec::with_capacity(live_entry.len());
    for &reg in live_entry {
        let fact = param_fact(function, &types, reg);
        initial.push(refine_live(fact, entry_ranges, reg));
    }
    states[entry] = Some(initial);
    let mut queued = vec![false; blocks];
    let mut work = Vec::new();
    queued[entry] = true;
    work.push(entry);
    Some(Seed {
        types,
        states,
        queued,
        work,
    })
}

fn propagate_terminator(
    terminator: &MirTerminator,
    index: usize,
    scratch: &Scratch,
    states: &mut [Option<Vec<Fact>>],
    propagation: &mut Propagation<'_>,
    dominators: &Dominators,
) {
    match terminator {
        MirTerminator::Goto(target) => propagation.propagate(
            states,
            target.index(),
            scratch,
            dominators.dominates(target.index(), index),
        ),
        MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        } => {
            let outcome = scratch.get(*condition).truth();
            if outcome != Some(false) {
                propagation.propagate(
                    states,
                    then_block.index(),
                    scratch,
                    dominators.dominates(then_block.index(), index),
                );
            }
            if outcome != Some(true) {
                propagation.propagate(
                    states,
                    else_block.index(),
                    scratch,
                    dominators.dominates(else_block.index(), index),
                );
            }
        }
        _ => {}
    }
}

pub fn solve(function: &MirFunction) -> Option<SparseSolution> {
    let blocks = function.blocks.len();
    let instr_count: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if instr_count > MAX_FUNCTION_INSTRS {
        return None;
    }
    let timer = std::time::Instant::now();
    let live = LiveInfo::build(function);
    let build_ms = timer.elapsed().as_secs_f64() * 1000.0;
    let timer = std::time::Instant::now();
    let ranges = crate::opt_bce::range_states(function);
    let ranges_ms = timer.elapsed().as_secs_f64() * 1000.0;
    let timer = std::time::Instant::now();
    if function.entry.index() >= blocks {
        return Some(SparseSolution {
            live,
            states: vec![None; blocks],
        });
    }
    let Seed {
        types,
        mut states,
        mut queued,
        mut work,
    } = seed_states(function, &live, &ranges, blocks)?;
    let thresholds = collect_thresholds(function);
    let dominators = Dominators::compute(function);
    let mut propagation = Propagation {
        live: &live,
        ranges: &ranges,
        thresholds: &thresholds,
        queued: &mut queued,
        work: &mut work,
    };
    let mut scratch = Scratch::new(function.vregs.len());
    let mut visits = 0_usize;
    let mut work_units = 0_usize;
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
        let Some(block) = function.blocks.get(index) else {
            continue;
        };
        let live_count = live.live_list.get(index).map_or(0, Vec::len);
        let cost = live_count
            .saturating_mul(4)
            .saturating_add(block.instrs.len().saturating_mul(2));
        work_units = work_units.saturating_add(cost);
        if work_units > MAX_WORK {
            truncated = true;
            break;
        }
        let Some(live_list) = live.live_list.get(index) else {
            continue;
        };
        let Some(state_vec) = states.get(index).and_then(Option::as_ref) else {
            continue;
        };
        scratch.load(live_list, state_vec);
        for instr in &block.instrs {
            transfer_instr(instr, &mut scratch, &types);
        }
        if let Some(terminator) = &block.terminator {
            propagate_terminator(
                terminator,
                index,
                &scratch,
                &mut states,
                &mut propagation,
                &dominators,
            );
        }
    }
    if truncated {
        return None;
    }
    let solve_ms = timer.elapsed().as_secs_f64() * 1000.0;
    let timer = std::time::Instant::now();
    narrow(function, &live, &types, &mut states);
    let narrow_ms = timer.elapsed().as_secs_f64() * 1000.0;
    let total = build_ms + ranges_ms + solve_ms + narrow_ms;
    if total >= 0.4 && std::env::var_os("BPC_PROFILE_PASSES").is_some() {
        eprintln!(
            "GAL {}: build={build_ms:.3} ranges={ranges_ms:.3} solve={solve_ms:.3} narrow={narrow_ms:.3} visits={visits}",
            function.name
        );
    }
    Some(SparseSolution { live, states })
}

fn refine_live(fact: Fact, ranges: Option<&[Range]>, reg: MirVReg) -> Fact {
    ranges
        .and_then(|row| row.get(reg.index()))
        .map_or(fact, |range| fact.refine_range(*range))
}

fn param_fact(function: &MirFunction, types: &[Ty], reg: MirVReg) -> Fact {
    if !types.get(reg.index()).is_some_and(supported_type) {
        return Fact::top();
    }
    for (param, hint) in function.params.iter().zip(&function.param_ranges) {
        if *param == reg
            && let Some((lo, hi)) = hint
            && lo <= hi
        {
            return Fact::from_range(Range { lo: *lo, hi: *hi });
        }
    }
    Fact::top()
}

struct Propagation<'a> {
    live: &'a LiveInfo,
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
        scratch: &Scratch,
        widen: bool,
    ) {
        let Some(slot) = states.get_mut(target) else {
            return;
        };
        let Some(live_list) = self.live.live_list.get(target) else {
            return;
        };
        let target_ranges = self.ranges.get(target).and_then(|row| row.as_deref());
        let changed = match slot {
            None => {
                let mut values = Vec::with_capacity(live_list.len());
                for &reg in live_list {
                    let fact = scratch.get(reg);
                    values.push(refine_live(fact, target_ranges, reg));
                }
                *slot = Some(values);
                true
            }
            Some(current) => {
                let mut changed = false;
                for (slot_value, &reg) in current.iter_mut().zip(live_list.iter()) {
                    let left = *slot_value;
                    let right = scratch.get(reg);
                    let merged = if widen {
                        widen_fact(left, right, self.thresholds)
                    } else {
                        left.join(right)
                    };
                    let refined = refine_live(merged, target_ranges, reg);
                    if refined != left {
                        *slot_value = refined;
                        changed = true;
                    }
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

fn narrow(function: &MirFunction, live: &LiveInfo, types: &[Ty], states: &mut [Option<Vec<Fact>>]) {
    let blocks = function.blocks.len();
    let mut scratch = Scratch::new(function.vregs.len());
    for _ in 0..MAX_NARROW_ROUNDS {
        let mut next: Vec<Option<Vec<Fact>>> = vec![None; blocks];
        for index in 0..blocks {
            let Some(live_list) = live.live_list.get(index) else {
                continue;
            };
            let Some(state_vec) = states.get(index).and_then(Option::as_ref) else {
                continue;
            };
            let Some(block) = function.blocks.get(index) else {
                continue;
            };
            scratch.load(live_list, state_vec);
            for instr in &block.instrs {
                transfer_instr(instr, &mut scratch, types);
            }
            match &block.terminator {
                Some(MirTerminator::Goto(target)) => {
                    add_incoming(&mut next, live, target.index(), &scratch);
                }
                Some(MirTerminator::Branch {
                    condition,
                    then_block,
                    else_block,
                }) => {
                    let outcome = scratch.get(*condition).truth();
                    if outcome != Some(true) {
                        add_incoming(&mut next, live, else_block.index(), &scratch);
                    }
                    if outcome != Some(false) {
                        add_incoming(&mut next, live, then_block.index(), &scratch);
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
            for (slot_value, &value) in current.iter_mut().zip(incoming.iter()) {
                let left = *slot_value;
                let narrowed = narrow_fact(left, value);
                if narrowed != left {
                    *slot_value = narrowed;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn add_incoming(next: &mut [Option<Vec<Fact>>], live: &LiveInfo, target: usize, scratch: &Scratch) {
    let Some(slot) = next.get_mut(target) else {
        return;
    };
    let Some(live_list) = live.live_list.get(target) else {
        return;
    };
    match slot {
        None => {
            let values = live_list.iter().map(|&reg| scratch.get(reg)).collect();
            *slot = Some(values);
        }
        Some(current) => {
            for (slot_value, &reg) in current.iter_mut().zip(live_list.iter()) {
                *slot_value = slot_value.join(scratch.get(reg));
            }
        }
    }
}
