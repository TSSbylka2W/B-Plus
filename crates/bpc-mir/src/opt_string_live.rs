use crate::ids::MirBlockId;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_string_cfg::{instr_uses, successors, term_uses};

pub struct Liveness {
    pub live_in: Vec<Vec<bool>>,
    pub live_out: Vec<Vec<bool>>,
    pub after: Vec<Vec<Vec<bool>>>,
}

pub fn analyze(function: &MirFunction) -> Liveness {
    let vars = function.vregs.len();
    let blocks = function.blocks.len();
    let succs = successors(function);
    let mut used = vec![vec![false; vars]; blocks];
    let mut defined = vec![vec![false; vars]; blocks];
    for (index, block) in function.blocks.iter().enumerate() {
        let mut local = vec![false; vars];
        for instr in &block.instrs {
            for reg in instr_uses(instr) {
                let var = reg.index();
                if var < vars && !local[var] {
                    used[index][var] = true;
                }
            }
            if let Some(var) = defined_vreg(instr)
                && var.index() < vars
            {
                defined[index][var.index()] = true;
                local[var.index()] = true;
            }
        }
        for reg in term_uses(block.terminator.as_ref()) {
            let var = reg.index();
            if var < vars && !local[var] {
                used[index][var] = true;
            }
        }
    }
    let mut live_in = vec![vec![false; vars]; blocks];
    let mut live_out = vec![vec![false; vars]; blocks];
    loop {
        let mut changed = false;
        for block in 0..blocks {
            let mut out = vec![false; vars];
            for &succ in &succs[block] {
                if let Some(row) = live_in.get(succ) {
                    for (slot, value) in out.iter_mut().zip(row) {
                        *slot |= *value;
                    }
                }
            }
            live_out[block] = out;
            for var in 0..vars {
                let value = used[block][var] || (live_out[block][var] && !defined[block][var]);
                if value != live_in[block][var] {
                    live_in[block][var] = value;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut after = Vec::with_capacity(blocks);
    for (index, block) in function.blocks.iter().enumerate() {
        let count = block.instrs.len();
        let mut rows = vec![Vec::new(); count];
        let mut live = live_out[index].clone();
        for pos in (0..count).rev() {
            rows[pos].clone_from(&live);
            let instr = &block.instrs[pos];
            if let Some(dest) = defined_vreg(instr)
                && let Some(slot) = live.get_mut(dest.index())
            {
                *slot = false;
            }
            for reg in instr_uses(instr) {
                if let Some(slot) = live.get_mut(reg.index()) {
                    *slot = true;
                }
            }
        }
        after.push(rows);
    }
    Liveness {
        live_in,
        live_out,
        after,
    }
}

pub fn live_before_instr(instr: &MirInstr, after: &[bool]) -> Vec<bool> {
    let mut before = after.to_vec();
    if let Some(dest) = defined_vreg(instr)
        && let Some(slot) = before.get_mut(dest.index())
    {
        *slot = false;
    }
    for reg in instr_uses(instr) {
        if let Some(slot) = before.get_mut(reg.index()) {
            *slot = true;
        }
    }
    before
}

pub fn group_live(group: &[usize], live: &[bool]) -> bool {
    group
        .iter()
        .any(|&member| live.get(member).copied().unwrap_or(false))
}

pub fn edge_targets(term: &MirTerminator) -> Vec<MirBlockId> {
    let mut targets = Vec::new();
    match term {
        MirTerminator::Goto(target) => targets.push(*target),
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            targets.push(*then_block);
            if else_block != then_block {
                targets.push(*else_block);
            }
        }
        _ => {}
    }
    targets
}

pub fn param_set(function: &MirFunction) -> Vec<bool> {
    let mut params = vec![false; function.vregs.len()];
    for &param in &function.params {
        if let Some(slot) = params.get_mut(param.index()) {
            *slot = true;
        }
    }
    if let Some(sret) = function.sret
        && let Some(slot) = params.get_mut(sret.index())
    {
        *slot = true;
    }
    params
}

pub fn derived_set(function: &MirFunction) -> Vec<bool> {
    let vars = function.vregs.len();
    let mut derived = vec![false; vars];
    for block in &function.blocks {
        for instr in &block.instrs {
            let dest = match instr {
                MirInstr::Offset { dest, .. }
                | MirInstr::Index { dest, .. }
                | MirInstr::Load { dest, .. }
                | MirInstr::LoadBe { dest, .. }
                | MirInstr::GlobalAddr { dest, .. }
                | MirInstr::SlotAddr { dest, .. }
                | MirInstr::Opaque { dest, .. }
                | MirInstr::ReadEvent { dest, .. } => Some(*dest),
                _ => None,
            };
            if let Some(dest) = dest
                && let Some(slot) = derived.get_mut(dest.index())
            {
                *slot = true;
            }
        }
    }
    derived
}
