use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirTerminator};
use crate::opt_stream_fusion_loops::LoopInfo;
use crate::opt_stream_fusion_mem::bodies_independent;
use crate::opt_stream_fusion_ops::{
    ValueFacts, ValueKey, collect_defs, collect_uses, movable_setup,
};
use std::collections::HashSet;

pub fn can_fuse(
    function: &MirFunction,
    first: &LoopInfo,
    second: &LoopInfo,
    facts: &ValueFacts,
    preds: &[Vec<usize>],
) -> bool {
    if preds.get(first.exit).map(Vec::as_slice) != Some(&[first.header][..]) {
        return false;
    }
    if !iteration_spaces_match(function, first, second) {
        return false;
    }
    let Some(preheader) = function.blocks.get(second.preheader) else {
        return false;
    };
    if !preheader
        .instrs
        .iter()
        .all(|instr| movable_setup(instr, facts))
    {
        return false;
    }
    if !dependencies_clear(function, first, second) {
        return false;
    }
    bodies_independent(function, first.body, first.index, second.body, second.index)
}

fn iteration_spaces_match(function: &MirFunction, first: &LoopInfo, second: &LoopInfo) -> bool {
    if first.op != second.op
        || first.start_key != second.start_key
        || first.end_key != second.end_key
    {
        return false;
    }
    let (first_defs, _) = collect_blocks(function, &[first.header, first.body, first.latch]);
    let (second_defs, _) = collect_blocks(function, &[second.header, second.body, second.latch]);
    for key in [first.start_key, first.end_key] {
        if let ValueKey::Reg(reg) = key
            && (first_defs.contains(&reg) || second_defs.contains(&reg))
        {
            return false;
        }
    }
    true
}

fn dependencies_clear(function: &MirFunction, first: &LoopInfo, second: &LoopInfo) -> bool {
    let (first_defs, first_uses) =
        collect_blocks(function, &[first.header, first.body, first.latch]);
    let (second_defs, second_uses) =
        collect_blocks(function, &[second.header, second.body, second.latch]);
    let (setup_defs, setup_uses) = collect_blocks(function, &[second.preheader]);
    if !setup_defs.is_disjoint(&first_uses) || !setup_defs.is_disjoint(&first_defs) {
        return false;
    }
    if !setup_uses.is_disjoint(&first_defs) {
        return false;
    }
    second_defs.is_disjoint(&first_uses) && second_uses.is_disjoint(&first_defs)
}

fn collect_blocks(
    function: &MirFunction,
    blocks: &[usize],
) -> (HashSet<MirVReg>, HashSet<MirVReg>) {
    let mut defs = HashSet::new();
    let mut uses = HashSet::new();
    for &index in blocks {
        let Some(block) = function.blocks.get(index) else {
            continue;
        };
        for instr in &block.instrs {
            collect_defs(instr, &mut defs);
            collect_uses(instr, &mut uses);
        }
        if let Some(terminator) = block.terminator.as_ref() {
            collect_terminator_uses(terminator, &mut uses);
        }
    }
    (defs, uses)
}

fn collect_terminator_uses(terminator: &MirTerminator, uses: &mut HashSet<MirVReg>) {
    match terminator {
        MirTerminator::Branch { condition, .. } => {
            uses.insert(*condition);
        }
        MirTerminator::Return(Some(value)) => {
            uses.insert(*value);
        }
        MirTerminator::Goto(_) | MirTerminator::Return(None) | MirTerminator::Unreachable => {}
    }
}
