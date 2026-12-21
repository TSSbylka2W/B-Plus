use crate::ir::MirFunction;
use crate::opt_memory_pack_slots::Effect;
use crate::opt_string_cfg::successors;

pub struct Liveness {
    pub live_in: Vec<Vec<bool>>,
    pub after: Vec<Vec<Vec<bool>>>,
}

fn transfer(effect: &Effect, live: &mut [bool], safe: &[bool]) {
    for write in &effect.writes {
        if write.full
            && safe.get(write.slot.index()).copied().unwrap_or(false)
            && let Some(entry) = live.get_mut(write.slot.index())
        {
            *entry = false;
        }
    }
    for read in &effect.reads {
        if safe.get(read.index()).copied().unwrap_or(false)
            && let Some(entry) = live.get_mut(read.index())
        {
            *entry = true;
        }
    }
}

fn all_live(function: &MirFunction, slots: usize) -> Liveness {
    let row = vec![true; slots];
    Liveness {
        live_in: vec![row.clone(); function.blocks.len()],
        after: function
            .blocks
            .iter()
            .map(|block| vec![row.clone(); block.instrs.len()])
            .collect(),
    }
}

pub fn compute(function: &MirFunction, effects: &[Vec<Effect>], safe: &[bool]) -> Liveness {
    let blocks = function.blocks.len();
    let slots = safe.len();
    if blocks == 0 || effects.len() != blocks || slots == 0 {
        return Liveness {
            live_in: vec![Vec::new(); blocks],
            after: function
                .blocks
                .iter()
                .map(|block| vec![Vec::new(); block.instrs.len()])
                .collect(),
        };
    }
    let succ = successors(function);
    let mut live_in = vec![vec![false; slots]; blocks];
    let mut live_out = vec![vec![false; slots]; blocks];
    let max_rounds = blocks
        .saturating_mul(slots)
        .saturating_add(blocks)
        .saturating_add(16)
        .min(100_000);
    let mut converged = false;
    for _ in 0..max_rounds {
        let mut changed = false;
        for block in (0..blocks).rev() {
            let mut out = vec![false; slots];
            for &target in succ.get(block).map_or(&[][..], Vec::as_slice) {
                if let Some(row) = live_in.get(target) {
                    for slot in 0..slots {
                        if row[slot] {
                            out[slot] = true;
                        }
                    }
                }
            }
            let mut live = out.clone();
            for effect in effects[block].iter().rev() {
                transfer(effect, &mut live, safe);
            }
            if live_out[block] != out {
                live_out[block] = out;
                changed = true;
            }
            if live_in[block] != live {
                live_in[block] = live;
                changed = true;
            }
        }
        if !changed {
            converged = true;
            break;
        }
    }
    if !converged {
        return all_live(function, slots);
    }
    let mut after = Vec::with_capacity(blocks);
    for block in 0..blocks {
        let count = effects[block].len();
        let mut states = vec![vec![false; slots]; count];
        let mut live = live_out[block].clone();
        for position in (0..count).rev() {
            states[position].clone_from(&live);
            transfer(&effects[block][position], &mut live, safe);
        }
        after.push(states);
    }
    Liveness { live_in, after }
}
