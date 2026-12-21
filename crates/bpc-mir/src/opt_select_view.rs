use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt_select_scan::{
    collect_outside_mentions, predecessor_counts, single_def_consts, speculatable, written_dest,
};
use std::collections::{HashMap, HashSet};

pub struct Diamond {
    pub head: usize,
    pub merge: usize,
    pub condition: MirVReg,
    pub destinations: Vec<MirVReg>,
    pub then_instrs: Vec<MirInstr>,
    pub else_instrs: Vec<MirInstr>,
    pub snap_condition: bool,
}

const MAX_IF_CONV_INSTRS: usize = 3;
const MAX_IF_CONV_IMBALANCE: usize = 3;

struct BranchView {
    instrs: Vec<MirInstr>,
    target: MirBlockId,
    written: HashSet<MirVReg>,
    blocks: Vec<usize>,
}

fn branch_cost(instrs: &[MirInstr]) -> usize {
    let select_conditions: HashSet<MirVReg> = instrs
        .iter()
        .filter_map(|instr| match instr {
            MirInstr::Select { condition, .. } => Some(*condition),
            _ => None,
        })
        .collect();
    instrs
        .iter()
        .filter(|instr| {
            let cheap = match instr {
                MirInstr::Select { .. } => true,
                MirInstr::Binary { dest, .. } => select_conditions.contains(dest),
                _ => false,
            };
            !cheap
                && !matches!(
                    instr,
                    MirInstr::Copy { .. } | MirInstr::Const { .. } | MirInstr::Cast { .. }
                )
        })
        .count()
}

pub fn find_diamond(function: &MirFunction) -> Option<Diamond> {
    let predicates = predecessor_counts(function);
    let static_consts = single_def_consts(function);
    let entry = function.entry.index();
    for (head, block) in function.blocks.iter().enumerate() {
        let Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) = block.terminator.as_ref()
        else {
            continue;
        };
        let then_index = then_block.index();
        let else_index = else_block.index();
        if then_index == else_index
            || then_index == head
            || else_index == head
            || then_index == entry
            || else_index == entry
            || block
                .instrs
                .iter()
                .any(|instr| matches!(instr, MirInstr::Call { .. }))
        {
            continue;
        }
        if predicates.get(then_index).copied().unwrap_or(0) != 1
            || predicates.get(else_index).copied().unwrap_or(0) != 1
        {
            continue;
        }
        let forbidden = [head, entry, then_index, else_index];
        let Some(then_view) = branch_view(
            function,
            then_index,
            &static_consts,
            &predicates,
            &forbidden,
        ) else {
            continue;
        };
        let Some(else_view) = branch_view(
            function,
            else_index,
            &static_consts,
            &predicates,
            &forbidden,
        ) else {
            continue;
        };
        if then_view.target != else_view.target {
            continue;
        }
        let then_cost = branch_cost(&then_view.instrs);
        let else_cost = branch_cost(&else_view.instrs);
        if then_cost > MAX_IF_CONV_INSTRS
            || else_cost > MAX_IF_CONV_INSTRS
            || then_cost.abs_diff(else_cost) > MAX_IF_CONV_IMBALANCE
        {
            continue;
        }
        let merge = then_view.target.index();
        if merge >= function.blocks.len()
            || then_view.blocks.contains(&merge)
            || else_view.blocks.contains(&merge)
        {
            continue;
        }
        let Some(destinations) = select_destinations(function, &forbidden, &then_view, &else_view)
        else {
            continue;
        };
        let snap_condition = destinations.contains(condition);
        return Some(Diamond {
            head,
            merge,
            condition: *condition,
            destinations,
            then_instrs: then_view.instrs,
            else_instrs: else_view.instrs,
            snap_condition,
        });
    }
    None
}

fn select_destinations(
    function: &MirFunction,
    forbidden: &[usize],
    then_view: &BranchView,
    else_view: &BranchView,
) -> Option<Vec<MirVReg>> {
    let written: HashSet<MirVReg> = then_view
        .written
        .union(&else_view.written)
        .copied()
        .collect();
    if written.is_empty() {
        return None;
    }
    let mentioned =
        collect_outside_mentions(function, forbidden, &then_view.blocks, &else_view.blocks);
    let mut destinations: Vec<MirVReg> = written.intersection(&mentioned).copied().collect();
    if destinations.is_empty() {
        return None;
    }
    destinations.sort_by_key(|reg| reg.index());
    Some(destinations)
}

fn branch_view(
    function: &MirFunction,
    start: usize,
    static_consts: &HashMap<MirVReg, u64>,
    predicates: &[usize],
    forbidden: &[usize],
) -> Option<BranchView> {
    let mut consts = static_consts.clone();
    let mut written = HashSet::new();
    let mut instrs = Vec::new();
    let mut blocks = Vec::new();
    let mut current = start;
    let target = loop {
        let block = function.blocks.get(current)?;
        let Some(MirTerminator::Goto(next)) = block.terminator.as_ref() else {
            return None;
        };
        for instr in &block.instrs {
            if !speculatable(instr, &consts) {
                return None;
            }
            let dest = written_dest(instr)?;
            consts.remove(&dest);
            if let MirInstr::Const {
                value: MirConst::Int(value),
                ..
            } = instr
            {
                consts.insert(dest, *value);
            }
            written.insert(dest);
            instrs.push(instr.clone());
        }
        blocks.push(current);
        let next_index = next.index();
        let follow = predicates.get(next_index).copied().unwrap_or(0) == 1
            && !forbidden.contains(&next_index)
            && !blocks.contains(&next_index);
        if follow {
            current = next_index;
            continue;
        }
        break *next;
    };
    Some(BranchView {
        instrs,
        target,
        written,
        blocks,
    })
}
