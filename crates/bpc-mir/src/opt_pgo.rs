use crate::ids::MirBlockId;
use crate::ir::{MirBlock, MirFunction, MirProgram, MirTerminator};
use std::cmp::Reverse;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Profile {
    pub functions: HashMap<String, Vec<u64>>,
}

impl Profile {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn hits(&self, function: &str) -> Option<&[u64]> {
        self.functions.get(function).map(Vec::as_slice)
    }
}

pub fn apply_profile(program: &mut MirProgram, profile: &Profile) -> usize {
    let mut changed = 0_usize;
    for function in &mut program.functions {
        if function.secret {
            continue;
        }
        let Some(hits) = profile.hits(&function.name) else {
            continue;
        };
        if reorder_blocks(function, hits) {
            changed = changed.saturating_add(1);
        }
    }
    changed
}

pub fn reorder_blocks(function: &mut MirFunction, hits: &[u64]) -> bool {
    let count = function.blocks.len();
    if count < 2 || hits.iter().all(|value| *value == 0) {
        return false;
    }
    let entry = function.entry.index();
    if entry >= count {
        return false;
    }
    let mut rest: Vec<usize> = (0..count).filter(|index| *index != entry).collect();
    rest.sort_by_key(|index| (Reverse(hits.get(*index).copied().unwrap_or(0)), *index));
    let mut order = Vec::with_capacity(count);
    order.push(entry);
    order.extend(rest);
    if order.iter().enumerate().all(|(new, old)| new == *old) {
        return false;
    }
    let mut remap = vec![MirBlockId::new(0); count];
    for (new_index, old_index) in order.iter().enumerate() {
        if let Some(slot) = remap.get_mut(*old_index) {
            *slot = MirBlockId::new(new_index);
        }
    }
    let old_blocks = std::mem::take(&mut function.blocks);
    let mut slots: Vec<Option<MirBlock>> = old_blocks.into_iter().map(Some).collect();
    let mut blocks = Vec::with_capacity(count);
    for old_index in &order {
        let Some(mut block) = slots.get_mut(*old_index).and_then(Option::take) else {
            return false;
        };
        remap_terminator(&mut block.terminator, &remap);
        blocks.push(block);
    }
    function.blocks = blocks;
    function.entry = remap
        .get(entry)
        .copied()
        .unwrap_or_else(|| MirBlockId::new(0));
    true
}

fn remap_terminator(terminator: &mut Option<MirTerminator>, remap: &[MirBlockId]) {
    let Some(current) = terminator.as_mut() else {
        return;
    };
    let map = |id: MirBlockId| remap.get(id.index()).copied().unwrap_or(id);
    match current {
        MirTerminator::Goto(target) => *target = map(*target),
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            *then_block = map(*then_block);
            *else_block = map(*else_block);
        }
        MirTerminator::Return(_) | MirTerminator::Unreachable => {}
    }
}
