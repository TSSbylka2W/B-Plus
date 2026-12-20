use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt_select_scan::{
    collect_reads, outside_mentions, predecessor_counts, single_def_consts, speculatable,
    written_dest,
};
use std::collections::{HashMap, HashSet};

pub struct Diamond {
    pub head: usize,
    pub merge: usize,
    pub condition: MirVReg,
    pub dest: MirVReg,
    pub then_instrs: Vec<MirInstr>,
    pub else_instrs: Vec<MirInstr>,
    pub snap_condition: bool,
}

struct BranchView {
    instrs: Vec<MirInstr>,
    target: MirBlockId,
    written: HashSet<MirVReg>,
    write_count: HashMap<MirVReg, usize>,
    reads: HashSet<MirVReg>,
    blocks: Vec<usize>,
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
        let merge = then_view.target.index();
        if merge >= function.blocks.len()
            || then_view.blocks.contains(&merge)
            || else_view.blocks.contains(&merge)
        {
            continue;
        }
        let Some(dest) = choose_dest(&then_view, &else_view) else {
            continue;
        };
        if validate_branch(&then_view, dest).is_none()
            || validate_branch(&else_view, dest).is_none()
        {
            continue;
        }
        if temps_isolated(function, &forbidden, &then_view, &else_view, dest) {
            continue;
        }
        let condition_written =
            then_view.written.contains(condition) || else_view.written.contains(condition);
        return Some(Diamond {
            head,
            merge,
            condition: *condition,
            dest,
            then_instrs: then_view.instrs,
            else_instrs: else_view.instrs,
            snap_condition: condition_written,
        });
    }
    None
}

fn temps_isolated(
    function: &MirFunction,
    forbidden: &[usize],
    then_view: &BranchView,
    else_view: &BranchView,
    dest: MirVReg,
) -> bool {
    let then_temps: HashSet<MirVReg> = then_view
        .written
        .iter()
        .copied()
        .filter(|reg| *reg != dest)
        .collect();
    if else_view.reads.iter().any(|reg| then_temps.contains(reg)) {
        return true;
    }
    let temps: HashSet<MirVReg> = then_temps
        .union(&else_view.written)
        .copied()
        .filter(|reg| *reg != dest)
        .collect();
    outside_mentions(
        function,
        forbidden,
        &then_view.blocks,
        &else_view.blocks,
        &temps,
    )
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
    let mut write_count: HashMap<MirVReg, usize> = HashMap::new();
    let mut reads = HashSet::new();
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
            let mut local_reads = Vec::new();
            collect_reads(instr, &mut local_reads);
            reads.extend(local_reads);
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
            *write_count.entry(dest).or_insert(0) += 1;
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
        write_count,
        reads,
        blocks,
    })
}

fn choose_dest(then_view: &BranchView, else_view: &BranchView) -> Option<MirVReg> {
    let common: Vec<MirVReg> = then_view
        .written
        .intersection(&else_view.written)
        .copied()
        .collect();
    match common.len() {
        1 => Some(common[0]),
        0 => {
            let then_empty = then_view.instrs.is_empty();
            let else_empty = else_view.instrs.is_empty();
            if then_empty == else_empty {
                return None;
            }
            let view = if else_empty { then_view } else { else_view };
            written_dest(view.instrs.last()?)
        }
        _ => None,
    }
}

fn validate_branch(view: &BranchView, dest: MirVReg) -> Option<()> {
    let Some(count) = view.write_count.get(&dest).copied() else {
        return Some(());
    };
    if count != 1 {
        return None;
    }
    if written_dest(view.instrs.last()?) != Some(dest) {
        return None;
    }
    Some(())
}
